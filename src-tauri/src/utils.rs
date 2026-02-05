use std::collections::HashMap;

lazy_static! {
    pub static ref GAME_OPTIMIZATIONS: HashMap<u32, &'static str> = {
        let mut m = HashMap::new();
        // Example: Game ID 12345 needs windowed mode
        m.insert(12345, "-windowed -w 1920 -h 1080");
        // Add more based on research
        m
    };
}

lazy_static! {
    pub static ref GAMING_PACKAGES: Vec<&'static str> =
        vec!["mangohud", "gamemode", "gamemoded", "pkg-config",];
}

lazy_static! {
    pub static ref DISTRO_MAPPING: HashMap<&'static str, &'static str> = {
        let mut m = HashMap::new();
        m.insert("ubuntu", "ubuntu");
        m.insert("debian", "debian");
        m.insert("fedora", "fedora");
        m.insert("centos", "centos");
        m.insert("rhel", "rhel");
        m.insert("opensuse", "opensuse");
        m.insert("sles", "sles");
        m.insert("arch", "arch");
        m.insert("manjaro", "manjaro");
        m.insert("cachyos", "arch");
        m.insert("pop", "pop");
        m.insert("linuxmint", "linuxmint");
        m.insert("zorin", "zorin");
        m.insert("elementary", "elementary");
        m
    };
}

pub fn normalize_distro_id(id: &str) -> String {
    DISTRO_MAPPING
        .get(id.to_lowercase().as_str())
        .unwrap_or(&id)
        .to_string()
}
