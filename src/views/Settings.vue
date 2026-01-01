<script setup>
import { ref, onMounted, watch } from "vue";

const settings = ref({
    darkMode: false,
    scanOnStartup: true,
    protonPrefix: "/opt/homebrew/share/steam/compatibilitytools.d/Proton-9.0/",
    updateInterval: 24, // hours
});

const saveSettings = () => {
    localStorage.setItem(
        "protonbuddy-settings",
        JSON.stringify(settings.value),
    );
};

onMounted(() => {
    const saved = localStorage.getItem("protonbuddy-settings");
    if (saved) {
        settings.value = JSON.parse(saved);
    }
});

watch(settings, saveSettings, { deep: true });
</script>

<template>
    <div class="settings-page">
        <h2>Settings</h2>
        <div class="setting-group">
            <label class="checkbox-label">
                Dark Mode
                <input type="checkbox" v-model="settings.darkMode" />
            </label>
            <label class="checkbox-label">
                Scan on Startup
                <input type="checkbox" v-model="settings.scanOnStartup" />
            </label>
        </div>
        <div class="setting-group">
            <label class="input-label">
                Proton Prefix
                <input v-model="settings.protonPrefix" type="text" />
            </label>
        </div>
        <div class="setting-group">
            <label class="input-label">
                Update Interval
                <input
                    type="range"
                    v-model.number="settings.updateInterval"
                    min="1"
                    max="168"
                    step="1"
                />
                <span style="margin-left: 1rem; font-weight: 500"
                    >{{ settings.updateInterval }} hours</span
                >
            </label>
        </div>
    </div>
</template>

<style lang="scss" scoped>
.settings-page {
    padding: 2rem;
    max-width: 800px;
    margin: 0 auto;
}

.setting-group {
    margin-bottom: 1.5rem;
    display: flex;
    flex-direction: column;
    gap: 1rem;
}

label {
    display: block;
    font-weight: 500;
    margin-bottom: 0.5rem;
}

.checkbox-label {
    display: flex;
    align-items: center;
    input {
        margin-left: 0.5rem;
        accent-color: #1a73e8;
        width: auto;
    }
}

.input-label {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    input {
        padding: 0.75rem;
        border: 1px solid #ddd;
        border-radius: 6px;
        font-size: 1rem;
        transition: border-color 0.2s;
        &:focus {
            outline: none;
            border-color: #1a73e8;
        }
    }
    input[type="range"] {
        padding: 0;
        height: 6px;
    }
}

input[type="range"] {
    &::-webkit-slider-thumb {
        appearance: none;
        height: 20px;
        width: 20px;
        border-radius: 50%;
        background: #1a73e8;
        cursor: pointer;
    }
    &::-moz-range-thumb {
        height: 20px;
        width: 20px;
        border-radius: 50%;
        background: #1a73e8;
        cursor: pointer;
        border: none;
    }
}

@media (max-width: 768px) {
    .settings-page {
        padding: 1rem;
    }
    .input-label {
        input {
            font-size: 16px;
        }
    }
}
</style>
