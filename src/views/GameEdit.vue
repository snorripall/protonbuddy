<script setup>
import { ref, computed, onMounted } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { invoke } from '@tauri-apps/api/core';

const route = useRoute();
const router = useRouter();
const gameId = route.params.gameId;

const game = ref(null);
const loading = ref(true);
const error = ref(null);
const saving = ref(false);

// Toggle states
const toggles = ref({
    gameMode: false,
    asyncCompute: false,
    disableEsync: false,
    forceVulkan: false,
    forceOpengl: false,
    nvidiaApi: false
});

// Toggle configurations
const toggleConfigs = [
    {
        key: 'gameMode',
        title: 'GameMode',
        description: 'Activates GameMode daemon for CPU/GPU optimization and reduced latency',
        launchOption: 'gamemoderun %command%',
        users: 17249,
        similarSetup: 300
    },
    {
        key: 'asyncCompute',
        title: 'Async Compute',
        description: 'Enables asynchronous shader compilation for improved performance',
        launchOption: 'DXVK_ASYNC=1 %command%',
        users: 2237,
        similarSetup: 23
    },
    {
        key: 'disableEsync',
        title: 'Disable ESYNC',
        description: 'Disables experimental synchronization for better compatibility',
        launchOption: 'PROTON_NO_ESYNC=1 %command%',
        users: 1310,
        similarSetup: 0
    },
    {
        key: 'forceVulkan',
        title: 'Force Vulkan',
        description: 'Forces the game to use Vulkan graphics API',
        launchOption: 'PROTON_USE_WINED3D=0 %command%',
        users: 17249,
        similarSetup: 300
    },
    {
        key: 'forceOpengl',
        title: 'Force OpenGL',
        description: 'Forces Proton to use OpenGL instead of Vulkan for compatibility',
        launchOption: 'PROTON_USE_WINED3D=1 %command%',
        users: 2237,
        similarSetup: 23
    },
    {
        key: 'nvidiaApi',
        title: 'NVIDIA API Support',
        description: 'Enables NVIDIA-specific features like DLSS and RTX',
        launchOption: 'PROTON_ENABLE_NVAPI=1 %command%',
        users: 1310,
        similarSetup: 0
    }
];

// Compute launch options from toggles
const launchOptions = computed(() => {
    const options = [];
    
    if (toggles.value.gameMode) {
        options.push('gamemoderun %command%');
    }
    if (toggles.value.asyncCompute) {
        options.push('DXVK_ASYNC=1 %command%');
    }
    if (toggles.value.disableEsync) {
        options.push('PROTON_NO_ESYNC=1 %command%');
    }
    if (toggles.value.forceVulkan) {
        options.push('PROTON_USE_WINED3D=0 %command%');
    }
    if (toggles.value.forceOpengl) {
        options.push('PROTON_USE_WINED3D=1 %command%');
    }
    if (toggles.value.nvidiaApi) {
        options.push('PROTON_ENABLE_NVAPI=1 %command%');
    }
    
    return options.join(' ');
});

// Parse existing launch options into toggles
const parseLaunchOptions = (options) => {
    if (!options) return;
    
    toggles.value.gameMode = options.includes('gamemoderun');
    toggles.value.asyncCompute = options.includes('DXVK_ASYNC=1');
    toggles.value.disableEsync = options.includes('PROTON_NO_ESYNC=1');
    toggles.value.forceVulkan = options.includes('PROTON_USE_WINED3D=0');
    toggles.value.forceOpengl = options.includes('PROTON_USE_WINED3D=1');
    toggles.value.nvidiaApi = options.includes('PROTON_ENABLE_NVAPI=1');
};

const loadGame = async () => {
    loading.value = true;
    error.value = null;
    
    try {
        const result = await invoke('scan_games', { forceRefresh: false });
        const foundGame = result.find(g => g.id === gameId);
        
        if (foundGame) {
            game.value = foundGame;
            parseLaunchOptions(foundGame.launch_options);
        } else {
            error.value = 'Game not found';
        }
    } catch (e) {
        console.error('Failed to load game:', e);
        error.value = (e && e.message) ? e.message : String(e);
    } finally {
        loading.value = false;
    }
};

const handleSave = async () => {
    saving.value = true;
    
    try {
        await invoke('save_launch_options', { 
            gameId: gameId, 
            launchOptions: launchOptions.value 
        });
        
        // Navigate back to games list after successful save
        router.push('/games');
    } catch (e) {
        console.error('Failed to save launch options:', e);
        error.value = `Failed to save: ${(e && e.message) ? e.message : String(e)}`;
    } finally {
        saving.value = false;
    }
};

const handleBack = () => {
    router.push('/games');
};

// Handle toggle changes with mutual exclusivity for Vulkan/OpenGL
const handleToggle = (key) => {
    if (key === 'forceVulkan' && toggles.value.forceVulkan) {
        toggles.value.forceOpengl = false;
    } else if (key === 'forceOpengl' && toggles.value.forceOpengl) {
        toggles.value.forceVulkan = false;
    }
};

onMounted(() => {
    loadGame();
});
</script>

<template>
    <div class="game-edit-page">
        <div v-if="loading" class="loading-state">
            <p>Loading game...</p>
        </div>
        
        <div v-else-if="error" class="error-state">
            <p>Error: {{ error }}</p>
            <button @click="handleBack" class="back-btn">Back to Games</button>
        </div>
        
        <div v-else-if="game" class="edit-content">
            <div class="header">
                <div class="header-left">
                    <button @click="handleBack" class="back-btn" aria-label="Back to games">
                        ← Back
                    </button>
                    <h2>{{ game.name }}</h2>
                </div>
                <button 
                    @click="handleSave" 
                    class="save-btn" 
                    :disabled="saving"
                    data-testid="save-button"
                >
                    {{ saving ? 'Saving...' : 'Save' }}
                </button>
            </div>
            
            <div class="tabs">
                <button class="tab active">Configuration</button>
                <button class="tab disabled" disabled>Performance</button>
            </div>
            
            <div class="section">
                <h3>Boosters</h3>
                <div class="toggle-grid">
                    <div 
                        v-for="config in toggleConfigs.slice(0, 3)" 
                        :key="config.key"
                        class="toggle-card"
                        :class="{ active: toggles[config.key] }"
                    >
                        <div class="toggle-header">
                            <h4>{{ config.title }}</h4>
                            <label class="toggle-switch">
                                <input 
                                    type="checkbox" 
                                    v-model="toggles[config.key]"
                                    @change="handleToggle(config.key)"
                                    :data-testid="`toggle-${config.key}`"
                                />
                                <span class="toggle-slider"></span>
                            </label>
                        </div>
                        <p class="description">{{ config.description }}</p>
                        <p class="stats">
                            Used by <span class="highlight">{{ config.users.toLocaleString() }}</span> players 
                            and <span class="highlight">{{ config.similarSetup }}</span> with a setup similar to yours
                        </p>
                    </div>
                </div>
            </div>
            
            <div class="section">
                <h3>Graphics</h3>
                <div class="toggle-grid">
                    <div 
                        v-for="config in toggleConfigs.slice(3)" 
                        :key="config.key"
                        class="toggle-card"
                        :class="{ active: toggles[config.key] }"
                    >
                        <div class="toggle-header">
                            <h4>{{ config.title }}</h4>
                            <label class="toggle-switch">
                                <input 
                                    type="checkbox" 
                                    v-model="toggles[config.key]"
                                    @change="handleToggle(config.key)"
                                    :data-testid="`toggle-${config.key}`"
                                />
                                <span class="toggle-slider"></span>
                            </label>
                        </div>
                        <p class="description">{{ config.description }}</p>
                        <p class="stats">
                            Used by <span class="highlight">{{ config.users.toLocaleString() }}</span> players 
                            and <span class="highlight">{{ config.similarSetup }}</span> with a setup similar to yours
                        </p>
                    </div>
                </div>
            </div>
            
            <div class="section">
                <div class="launch-options-header">
                    <h3>Launch Options</h3>
                    <span class="custom-options-label">Custom Options</span>
                </div>
                <div class="launch-options-field">
                    <input 
                        type="text" 
                        :value="launchOptions" 
                        readonly
                        class="launch-options-input"
                        data-testid="launch-options"
                        placeholder="Select toggles above to generate launch options..."
                    />
                </div>
            </div>
            
            <div class="section custom-options-section">
                <h3>Custom Options</h3>
                <p class="section-description">Here you can add your own options if needed.</p>
                <div class="custom-options-grid">
                    <div class="custom-option-column">
                        <label>Environment Variables</label>
                        <div class="option-display"></div>
                    </div>
                    <div class="custom-option-column">
                        <label>Wrappers</label>
                        <div class="option-display"></div>
                    </div>
                    <div class="custom-option-column">
                        <label>Application arguments</label>
                        <div class="option-display">{{ launchOptions ? '-' + launchOptions.replace(/%command%/g, '').trim().split(' ').filter(Boolean).map(opt => opt.replace(/^-+/, '')).join(' ') : '' }}</div>
                    </div>
                </div>
            </div>
        </div>
    </div>
</template>

<style lang="scss" scoped>
.game-edit-page {
    padding: 2rem;
    max-width: 1200px;
    margin: 0 auto;
}

.loading-state,
.error-state {
    text-align: center;
    padding: 3rem;
    color: $text-secondary;
}

.error-state {
    color: #e53935;
}

.header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 2rem;
    
    .header-left {
        display: flex;
        align-items: center;
        gap: 1rem;
        
        h2 {
            margin: 0;
            font-size: 2rem;
            color: $text-color;
        }
    }
}

.back-btn {
    background: transparent;
    border: 1px solid $darker-purple;
    color: $text-color;
    padding: 0.5rem 1rem;
    border-radius: 6px;
    cursor: pointer;
    font-size: 0.9rem;
    transition: all 0.2s;
    
    &:hover {
        background: $darker-purple;
    }
}

.save-btn {
    background: $primary-color;
    border: none;
    color: white;
    padding: 0.75rem 2rem;
    border-radius: 6px;
    cursor: pointer;
    font-size: 1rem;
    font-weight: 500;
    transition: all 0.2s;
    
    &:hover:not(:disabled) {
        background: lighten($primary-color, 10%);
    }
    
    &:disabled {
        opacity: 0.6;
        cursor: not-allowed;
    }
}

.tabs {
    display: flex;
    gap: 0.5rem;
    margin-bottom: 2rem;
    border-bottom: 1px solid $darker-purple;
    padding-bottom: 1rem;
}

.tab {
    background: transparent;
    border: none;
    color: $text-secondary;
    padding: 0.75rem 1.5rem;
    cursor: pointer;
    font-size: 1rem;
    border-radius: 6px;
    transition: all 0.2s;
    
    &.active {
        background: $primary-color;
        color: white;
    }
    
    &.disabled {
        opacity: 0.5;
        cursor: not-allowed;
    }
    
    &:hover:not(.disabled) {
        background: $darker-purple;
        color: $text-color;
    }
}

.section {
    margin-bottom: 2.5rem;
    
    h3 {
        margin: 0 0 1.5rem 0;
        font-size: 1.25rem;
        color: $text-color;
    }
}

.toggle-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(350px, 1fr));
    gap: 1rem;
}

.toggle-card {
    background: rgba($darker-purple, 0.3);
    border: 1px solid $darker-purple;
    border-radius: 8px;
    padding: 1.25rem;
    transition: all 0.2s;
    
    &.active {
        background: rgba($primary-color, 0.15);
        border-color: $primary-color;
    }
    
    &:hover {
        border-color: lighten($darker-purple, 10%);
    }
}

.toggle-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 0.75rem;
    
    h4 {
        margin: 0;
        font-size: 1rem;
        color: $text-color;
    }
}

.description {
    margin: 0 0 0.75rem 0;
    font-size: 0.9rem;
    color: $text-secondary;
    line-height: 1.4;
}

.stats {
    margin: 0;
    font-size: 0.8rem;
    color: $text-secondary;
    
    .highlight {
        color: $secondary-color;
        font-weight: 600;
    }
}

// Toggle Switch Styles
.toggle-switch {
    position: relative;
    display: inline-block;
    width: 44px;
    height: 24px;
    
    input {
        opacity: 0;
        width: 0;
        height: 0;
        
        &:checked + .toggle-slider {
            background-color: $primary-color;
        }
        
        &:checked + .toggle-slider:before {
            transform: translateX(20px);
        }
    }
}

.toggle-slider {
    position: absolute;
    cursor: pointer;
    top: 0;
    left: 0;
    right: 0;
    bottom: 0;
    background-color: $darker-purple;
    transition: 0.3s;
    border-radius: 24px;
    
    &:before {
        position: absolute;
        content: "";
        height: 18px;
        width: 18px;
        left: 3px;
        bottom: 3px;
        background-color: white;
        transition: 0.3s;
        border-radius: 50%;
    }
}

.launch-options-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 1rem;
}

.custom-options-label {
    color: $text-secondary;
    font-size: 0.9rem;
}

.launch-options-field {
    background: rgba($darker-purple, 0.3);
    border: 1px solid $darker-purple;
    border-radius: 8px;
    padding: 1rem;
}

.launch-options-input {
    width: 100%;
    background: transparent;
    border: none;
    color: $text-color;
    font-family: monospace;
    font-size: 0.95rem;
    outline: none;
    
    &::placeholder {
        color: $text-secondary;
    }
}

.custom-options-section {
    .section-description {
        margin: -1rem 0 1rem 0;
        color: $text-secondary;
        font-size: 0.9rem;
    }
}

.custom-options-grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 1rem;
}

.custom-option-column {
    label {
        display: block;
        color: $text-secondary;
        font-size: 0.85rem;
        margin-bottom: 0.5rem;
    }
}

.option-display {
    background: rgba($darker-purple, 0.3);
    border: 1px solid $darker-purple;
    border-radius: 6px;
    padding: 0.75rem;
    min-height: 40px;
    color: $text-secondary;
    font-family: monospace;
    font-size: 0.85rem;
}

@media (max-width: 768px) {
    .game-edit-page {
        padding: 1rem;
    }
    
    .header {
        flex-direction: column;
        gap: 1rem;
        align-items: flex-start;
        
        .header-left {
            flex-direction: column;
            align-items: flex-start;
            
            h2 {
                font-size: 1.5rem;
            }
        }
    }
    
    .toggle-grid {
        grid-template-columns: 1fr;
    }
    
    .custom-options-grid {
        grid-template-columns: 1fr;
    }
}
</style>
