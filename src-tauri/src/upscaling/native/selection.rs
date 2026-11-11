//! Coherent feature and companion selection; no path picker or layout conversion.

use super::super::artifacts::{AcquiredMember, ValidatedPackage};
use super::super::compatibility::{StructuralEvidence, assess};
use super::super::types::{
    CompatibilityStatus, ComponentKind, MutationAuthority, OperationKind, UpscalingError,
};
use super::binary::{self, BinaryRole};
use super::{
    NativeContext, NativeInventory, NativePlan, NativeReplacement, NativeSelection, Result,
    package_binding,
};
use std::path::Path;
use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

pub(super) fn plan(
    inventory: NativeInventory,
    context: &NativeContext,
    selections: &[NativeSelection<'_>],
) -> Result<NativePlan> {
    let api = context
        .environment
        .graphics_api
        .ok_or(UpscalingError::InvalidInput)?;
    if selections.is_empty()
        || context.compatibility.operation != OperationKind::NativeUpdate
        || context.compatibility.api != Some(api)
    {
        return Err(UpscalingError::InvalidInput);
    }
    let mut replacements: Vec<NativeReplacement> = Vec::new();
    let mut decisions = Vec::new();
    for (index, selection) in selections.iter().enumerate() {
        if !selection.component.can_manage()
            || selections[..index]
                .iter()
                .any(|prior| prior.component == selection.component)
        {
            return Err(UpscalingError::InvalidComponent);
        }
        let audit = selection.package.audit();
        if !audit.conflicts.is_empty() || !audit.missing_notices.is_empty() {
            return Err(UpscalingError::Conflict);
        }
        let package = package_binding(audit)?;
        let mut selected = false;
        for copy in &inventory.copies {
            let measured = binary::inspect(&copy.bytes);
            let related = copy.hint == selection.component
                || binary::split(selection.component) && binary::split(copy.hint)
                || measured.as_ref().is_ok_and(|role| {
                    role.component == selection.component
                        || binary::split(selection.component) && binary::split(role.component)
                });
            if !related {
                continue;
            }
            let role = measured?;
            if copy.hint != role.component
                && !(copy.hint == ComponentKind::FsrMonolithicApi
                    && role.component == ComponentKind::FsrLoader)
            {
                return Err(UpscalingError::InvalidComponent);
            }
            if role.component != selection.component
                && !(binary::split(selection.component) && binary::split(role.component))
            {
                return Err(UpscalingError::InvalidComponent);
            }
            selected |= role.component == selection.component;
            if role.api.is_some_and(|target_api| target_api != api)
                || role.api.is_none() && !binary::supports_api(&copy.bytes, api)
            {
                return Err(UpscalingError::Incompatible);
            }
            if binary::split(role.component) {
                companions(&inventory, copy, role)?;
            }
            let member = replacement(selection.package, role)?;
            let bytes = selection.package.read_member(&member.destination)?;
            if role.api.is_none() && !binary::supports_api(&bytes, api) {
                return Err(UpscalingError::Incompatible);
            }
            let mut request = context.compatibility.clone();
            request.app_id = Some(inventory.root.identity().app_id);
            request.component = Some(role.component);
            request.structure = StructuralEvidence {
                target_selected: true,
                path_valid: true,
                target_component: Some(role.component),
                replacement_component: member.component,
                target_machine: Some(role.machine),
                replacement_machine: member.machine,
                bundle_complete: true,
                loader_conflict: context.compatibility.structure.loader_conflict,
                originals_available: context.compatibility.structure.originals_available,
            };
            let decision = assess(&request);
            if !decision.structural_eligible
                || match decision.status {
                    CompatibilityStatus::Incompatible => true,
                    CompatibilityStatus::Unknown => !decision.experimental_eligible,
                    CompatibilityStatus::Compatible => false,
                }
            {
                return Err(UpscalingError::Incompatible);
            }
            if let Some(prior) = replacements
                .iter()
                .find(|prior| prior.authority == copy.authority)
            {
                if prior.after != member.sha256 || prior.package != package {
                    return Err(UpscalingError::Conflict);
                }
                continue;
            }
            decisions.push(decision);
            replacements.push(NativeReplacement {
                candidate: copy.candidate.clone(),
                authority: copy.authority.clone(),
                before: copy.before.clone(),
                component: role.component,
                package: package.clone(),
                member: member.destination.clone(),
                after: member.sha256.clone(),
                version: member.file_version.clone(),
            });
        }
        if !selected {
            return Err(UpscalingError::InvalidComponent);
        }
    }
    replacements.sort_by(|a, b| {
        a.authority
            .relative_path
            .as_bytes()
            .cmp(b.authority.relative_path.as_bytes())
    });
    let mut package_hashes = replacements
        .iter()
        .map(|copy| copy.package.clone())
        .collect::<Vec<_>>();
    package_hashes.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    package_hashes.dedup();
    let authority = MutationAuthority {
        installation: inventory.root.identity().clone(),
        build_id: context.build_id,
        environment: context.environment.clone(),
        package_hashes,
        selected_candidates: replacements
            .iter()
            .map(|copy| copy.candidate.clone())
            .collect(),
        experimental_acknowledged: context.compatibility.experimental_acknowledged,
        offline_acknowledged: context.compatibility.offline_acknowledged,
    };
    let bindings = replacements
        .iter()
        .map(|copy| {
            (
                &copy.authority,
                &copy.before,
                copy.component,
                &copy.package,
                &copy.member,
                &copy.after,
            )
        })
        .collect::<Vec<_>>();
    let encoded = serde_json::to_vec(&(&authority, &bindings, &decisions))
        .map_err(|_| UpscalingError::Integrity)?;
    let plan = NativePlan {
        id: super::Sha256Digest::of_bytes(&encoded),
        inventory,
        replacements,
        authority,
        decisions,
    };
    plan.revalidate(
        &selections
            .iter()
            .map(|choice| choice.package)
            .collect::<Vec<_>>(),
    )?;
    Ok(plan)
}

fn replacement(package: &ValidatedPackage, role: BinaryRole) -> Result<&AcquiredMember> {
    let mut matches = package.audit().members.iter().filter(|member| {
        member.materialized
            && member.production
            && member.component == Some(role.component)
            && member.machine == Some(role.machine)
            && member.api == role.api
    });
    let member = matches.next().ok_or(UpscalingError::InvalidComponent)?;
    if matches.next().is_some() {
        return Err(UpscalingError::Conflict);
    }
    Ok(member)
}

fn companions(
    inventory: &NativeInventory,
    selected: &super::inventory::BoundCopy,
    role: BinaryRole,
) -> Result<()> {
    let parent = |copy: &super::inventory::BoundCopy| {
        Path::new(OsStr::from_bytes(copy.authority.relative_path.as_bytes()))
            .parent()
            .map(Path::to_path_buf)
    };
    let mut loader = false;
    let mut provider = false;
    for copy in &inventory.copies {
        if parent(copy) != parent(selected) {
            continue;
        }
        if let Ok(other) = binary::inspect(&copy.bytes)
            && other.machine == role.machine
            && other.api == role.api
        {
            loader |= other.component == ComponentKind::FsrLoader;
            provider |= matches!(
                other.component,
                ComponentKind::FsrUpscalerProvider | ComponentKind::FsrFrameGenerationProvider
            );
        }
    }
    if !loader || !provider {
        return Err(UpscalingError::InvalidComponent);
    }
    Ok(())
}
