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

// Conflict detection state
const showConflictModal = ref(false);
const conflictData = ref({
    hasConflict: false,
    savedOptions: '',
    steamOptions: ''
});
const resolvingConflict = ref(false);

// Toggle states
const toggles = ref({
    gameMode: false,
    asyncCompute: false,
    disableEsync: false,
    forceVulkan: false,
    forceOpengl: false,
    nvidiaApi: false
});

// Custom options
const customEnvVars = ref([]); // Array of {key, value} objects
const customWrappers = ref([]); // Array of wrapper strings
const customArgs = ref([]); // Array of argument strings

// Input states for adding new custom options
const newEnvKey = ref('');
const newEnvValue = ref('');
const newWrapper = ref('');
const newArg = ref('');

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

// Known preset options for parsing
const presetEnvVars = ['DXVK_ASYNC=1', 'PROTON_NO_ESYNC=1', 'PROTON_USE_WINED3D=0', 'PROTON_USE_WINED3D=1', 'PROTON_ENABLE_NVAPI=1'];
const presetWrappers = ['gamemoderun'];

// Compute launch options from toggles and custom options
// Order: ENV_VARS → WRAPPERS → %command% → ARGS
const launchOptions = computed(() => {
    const parts = [];

    // 1. Environment variables from toggles
    if (toggles.value.asyncCompute) {
        parts.push('DXVK_ASYNC=1');
    }
    if (toggles.value.disableEsync) {
        parts.push('PROTON_NO_ESYNC=1');
    }
    if (toggles.value.forceVulkan) {
        parts.push('PROTON_USE_WINED3D=0');
    }
    if (toggles.value.forceOpengl) {
        parts.push('PROTON_USE_WINED3D=1');
    }
    if (toggles.value.nvidiaApi) {
        parts.push('PROTON_ENABLE_NVAPI=1');
    }

    // 1b. Custom environment variables
    customEnvVars.value.forEach(env => {
        parts.push(`${env.key}=${env.value}`);
    });

    // 2. Wrappers from toggles
    if (toggles.value.gameMode) {
        parts.push('gamemoderun');
    }

    // 2b. Custom wrappers
    customWrappers.value.forEach(wrapper => {
        parts.push(wrapper);
    });

    // 3. %command% placeholder
    parts.push('%command%');

    // 4. Application arguments
    customArgs.value.forEach(arg => {
        parts.push(arg);
    });

    return parts.join(' ');
});

// Parse existing launch options into toggles and custom options
const parseLaunchOptions = (options) => {
    if (!options) return;

    // Parse preset toggles
    toggles.value.gameMode = options.includes('gamemoderun');
    toggles.value.asyncCompute = options.includes('DXVK_ASYNC=1');
    toggles.value.disableEsync = options.includes('PROTON_NO_ESYNC=1');
    toggles.value.forceVulkan = options.includes('PROTON_USE_WINED3D=0');
    toggles.value.forceOpengl = options.includes('PROTON_USE_WINED3D=1');
    toggles.value.nvidiaApi = options.includes('PROTON_ENABLE_NVAPI=1');

    // Parse custom components
    // Split by %command% to separate before/after
    const commandIndex = options.indexOf('%command%');
    if (commandIndex === -1) return;

    const beforeCommand = options.substring(0, commandIndex).trim();
    const afterCommand = options.substring(commandIndex + '%command%'.length).trim();

    // Parse before %command%: env vars and wrappers
    const beforeParts = beforeCommand.split(/\s+/).filter(Boolean);
    const newEnvVars = [];
    const newWrappers = [];

    beforeParts.forEach(part => {
        // Check if it's an env var (contains = and no spaces)
        if (part.includes('=') && !part.includes(' ')) {
            // Skip preset env vars
            if (!presetEnvVars.includes(part)) {
                const [key, ...valueParts] = part.split('=');
                newEnvVars.push({ key, value: valueParts.join('=') });
            }
        } else {
            // It's a wrapper
            // Skip preset wrappers
            if (!presetWrappers.includes(part)) {
                newWrappers.push(part);
            }
        }
    });

    customEnvVars.value = newEnvVars;
    customWrappers.value = newWrappers;

    // Parse after %command%: application arguments
    if (afterCommand) {
        const args = afterCommand.split(/\s+/).filter(Boolean);
        customArgs.value = args;
    } else {
        customArgs.value = [];
    }
};

const loadGame = async () => {
    loading.value = true;
    error.value = null;

    try {
        const result = await invoke('scan_games', { forceRefresh: false });
        const foundGame = result.find(g => g.id === gameId);

        if (foundGame) {
            game.value = foundGame;
            const steamOptions = foundGame.launch_options || '';

            // Check for conflicts between saved config and Steam
            const conflict = await invoke('check_launch_options_conflict', {
                gameId: gameId,
                currentSteamOptions: steamOptions
            });

            if (conflict.hasConflict) {
                // Show conflict resolution modal
                conflictData.value = conflict;
                showConflictModal.value = true;
                loading.value = false;
                return;
            }

            // No conflict - proceed with normal loading
            await loadConfiguration(steamOptions);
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

const loadConfiguration = async (fallbackLaunchOptions) => {
    try {
        const config = await invoke('load_game_configuration', { gameId: gameId });

        if (config) {
            // Use structured config
            toggles.value = {
                gameMode: config.toggles.game_mode,
                asyncCompute: config.toggles.async_compute,
                disableEsync: config.toggles.disable_esync,
                forceVulkan: config.toggles.force_vulkan,
                forceOpengl: config.toggles.force_opengl,
                nvidiaApi: config.toggles.nvidia_api
            };
            customEnvVars.value = config.custom_env_vars || [];
            customWrappers.value = config.custom_wrappers || [];
            customArgs.value = config.custom_args || [];
        } else {
            // Fallback: parse launch options string (migration path)
            parseLaunchOptions(fallbackLaunchOptions);
        }
    } catch (e) {
        console.warn('Failed to load structured config, falling back to launch options parsing:', e);
        parseLaunchOptions(fallbackLaunchOptions);
    }
};

// Conflict resolution handlers
const useProtonBuddyConfig = async () => {
    resolvingConflict.value = true;
    try {
        // Save the ProtonBuddy config back to Steam (overwrite)
        await invoke('save_launch_options', {
            gameId: gameId,
            launchOptions: conflictData.value.savedOptions
        });

        showConflictModal.value = false;
        // Load the saved configuration
        await loadConfiguration(conflictData.value.savedOptions);
    } catch (e) {
        console.error('Failed to restore ProtonBuddy config:', e);
        error.value = `Failed to restore config: ${(e && e.message) ? e.message : String(e)}`;
    } finally {
        resolvingConflict.value = false;
        loading.value = false;
    }
};

const useSteamConfig = async () => {
    resolvingConflict.value = true;
    try {
        // Parse the Steam options and update our database
        parseLaunchOptions(conflictData.value.steamOptions);

        // Save the parsed configuration to database
        await invoke('save_game_configuration', {
            gameId: gameId,
            toggles: {
                game_mode: toggles.value.gameMode,
                async_compute: toggles.value.asyncCompute,
                disable_esync: toggles.value.disableEsync,
                force_vulkan: toggles.value.forceVulkan,
                force_opengl: toggles.value.forceOpengl,
                nvidia_api: toggles.value.nvidiaApi
            },
            customEnvVars: customEnvVars.value,
            customWrappers: customWrappers.value,
            customArgs: customArgs.value,
            launchOptions: conflictData.value.steamOptions
        });

        showConflictModal.value = false;
    } catch (e) {
        console.error('Failed to adopt Steam config:', e);
        error.value = `Failed to adopt Steam config: ${(e && e.message) ? e.message : String(e)}`;
    } finally {
        resolvingConflict.value = false;
        loading.value = false;
    }
};

const handleSave = async () => {
    saving.value = true;

    try {
        // Save structured configuration
        await invoke('save_game_configuration', {
            gameId: gameId,
            toggles: {
                game_mode: toggles.value.gameMode,
                async_compute: toggles.value.asyncCompute,
                disable_esync: toggles.value.disableEsync,
                force_vulkan: toggles.value.forceVulkan,
                force_opengl: toggles.value.forceOpengl,
                nvidia_api: toggles.value.nvidiaApi
            },
            customEnvVars: customEnvVars.value,
            customWrappers: customWrappers.value,
            customArgs: customArgs.value,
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

// Custom option handlers
const addEnvVar = () => {
    if (newEnvKey.value.trim() && newEnvValue.value.trim()) {
        customEnvVars.value.push({
            key: newEnvKey.value.trim(),
            value: newEnvValue.value.trim()
        });
        newEnvKey.value = '';
        newEnvValue.value = '';
    }
};

const addWrapper = () => {
    if (newWrapper.value.trim()) {
        customWrappers.value.push(newWrapper.value.trim());
        newWrapper.value = '';
    }
};

const addArg = () => {
    if (newArg.value.trim()) {
        customArgs.value.push(newArg.value.trim());
        newArg.value = '';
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
            
            <div class="section launch-options-section">
                <div class="launch-options-header">
                    <h3>Launch Options</h3>
                    <span class="launch-options-hint">ENV_VARS → WRAPPERS → %command% → ARGS</span>
                </div>
                <div class="launch-options-display">
                    <div class="launch-options-label">Generated Launch Command</div>
                    <div class="launch-options-value" data-testid="launch-options">
                        {{ launchOptions || 'Select toggles or add custom options to generate launch options...' }}
                    </div>
                </div>
            </div>
            
            <div class="section custom-options-section">
                <h3>Custom Options</h3>
                <p class="section-description">Add your own environment variables, wrappers, and application arguments.</p>
                <div class="custom-options-grid">
                    <!-- Environment Variables -->
                    <div class="custom-option-column">
                        <label>Environment Variables</label>
                        <div class="option-list">
                            <div v-for="(env, index) in customEnvVars" :key="index" class="option-item">
                                <span class="option-text">{{ env.key }}={{ env.value }}</span>
                                <button @click="customEnvVars.splice(index, 1)" class="remove-btn" aria-label="Remove">×</button>
                            </div>
                        </div>
                        <div class="add-option-row">
                            <input
                                v-model="newEnvKey"
                                type="text"
                                placeholder="KEY"
                                class="option-input key-input"
                                @keyup.enter="addEnvVar"
                            />
                            <span class="equals-sign">=</span>
                            <input
                                v-model="newEnvValue"
                                type="text"
                                placeholder="value"
                                class="option-input value-input"
                                @keyup.enter="addEnvVar"
                            />
                            <button @click="addEnvVar" class="add-btn" :disabled="!newEnvKey || !newEnvValue">+</button>
                        </div>
                    </div>

                    <!-- Wrappers -->
                    <div class="custom-option-column">
                        <label>Wrappers</label>
                        <div class="option-list">
                            <div v-for="(wrapper, index) in customWrappers" :key="index" class="option-item">
                                <span class="option-text">{{ wrapper }}</span>
                                <button @click="customWrappers.splice(index, 1)" class="remove-btn" aria-label="Remove">×</button>
                            </div>
                        </div>
                        <div class="add-option-row">
                            <input
                                v-model="newWrapper"
                                type="text"
                                placeholder="e.g., mangohud, obs-gamecapture"
                                class="option-input full-input"
                                @keyup.enter="addWrapper"
                            />
                            <button @click="addWrapper" class="add-btn" :disabled="!newWrapper">+</button>
                        </div>
                    </div>

                    <!-- Application Arguments -->
                    <div class="custom-option-column">
                        <label>Application Arguments</label>
                        <div class="option-list">
                            <div v-for="(arg, index) in customArgs" :key="index" class="option-item">
                                <span class="option-text">{{ arg }}</span>
                                <button @click="customArgs.splice(index, 1)" class="remove-btn" aria-label="Remove">×</button>
                            </div>
                        </div>
                        <div class="add-option-row">
                            <input
                                v-model="newArg"
                                type="text"
                                placeholder="e.g., --fullscreen, -novid"
                                class="option-input full-input"
                                @keyup.enter="addArg"
                            />
                            <button @click="addArg" class="add-btn" :disabled="!newArg">+</button>
                        </div>
                    </div>
                </div>
            </div>
        </div>

        <!-- Conflict Resolution Modal -->
        <div v-if="showConflictModal" class="modal-overlay" @click.self="showConflictModal = false">
            <div class="modal-content conflict-modal">
                <h3>Launch Options Conflict Detected</h3>
                <p class="conflict-description">
                    The launch options in Steam have been modified outside of ProtonBuddy.
                    Please choose which configuration to use:
                </p>

                <div class="conflict-options">
                    <div class="conflict-option">
                        <h4>ProtonBuddy Configuration</h4>
                        <div class="options-preview">{{ conflictData.savedOptions || '(empty)' }}</div>
                        <button
                            @click="useProtonBuddyConfig"
                            class="conflict-btn protonbuddy-btn"
                            :disabled="resolvingConflict"
                        >
                            {{ resolvingConflict ? 'Restoring...' : 'Use ProtonBuddy Config' }}
                        </button>
                        <p class="option-hint">This will overwrite the Steam launch options</p>
                    </div>

                    <div class="conflict-divider">OR</div>

                    <div class="conflict-option">
                        <h4>Steam Configuration</h4>
                        <div class="options-preview">{{ conflictData.steamOptions || '(empty)' }}</div>
                        <button
                            @click="useSteamConfig"
                            class="conflict-btn steam-btn"
                            :disabled="resolvingConflict"
                        >
                            {{ resolvingConflict ? 'Adopting...' : 'Use Steam Config' }}
                        </button>
                        <p class="option-hint">This will update ProtonBuddy with Steam's settings</p>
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

.launch-options-section {
    background: rgba($darker-purple, 0.2);
    border: 2px solid $primary-color;
    border-radius: 12px;
    padding: 1.5rem;
}

.launch-options-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 1rem;
}

.launch-options-hint {
    color: $secondary-color;
    font-size: 0.85rem;
    font-family: monospace;
    background: rgba($darker-purple, 0.5);
    padding: 0.25rem 0.75rem;
    border-radius: 4px;
}

.launch-options-display {
    background: rgba($darker-purple, 0.5);
    border: 1px solid $darker-purple;
    border-radius: 8px;
    padding: 1.25rem;
}

.launch-options-label {
    font-size: 0.8rem;
    color: $text-secondary;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    margin-bottom: 0.5rem;
}

.launch-options-value {
    font-family: 'Fira Code', 'JetBrains Mono', 'SF Mono', monospace;
    font-size: 1.1rem;
    color: $text-color;
    line-height: 1.5;
    word-break: break-all;
    background: rgba(0, 0, 0, 0.3);
    padding: 1rem;
    border-radius: 6px;
    border-left: 4px solid $primary-color;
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
    gap: 1.5rem;
}

.custom-option-column {
    label {
        display: block;
        color: $text-color;
        font-size: 0.9rem;
        font-weight: 500;
        margin-bottom: 0.75rem;
    }
}

.option-list {
    background: rgba($darker-purple, 0.3);
    border: 1px solid $darker-purple;
    border-radius: 6px;
    padding: 0.5rem;
    min-height: 80px;
    max-height: 150px;
    overflow-y: auto;
    margin-bottom: 0.5rem;
}

.option-item {
    display: flex;
    justify-content: space-between;
    align-items: center;
    background: rgba($darker-purple, 0.5);
    border-radius: 4px;
    padding: 0.4rem 0.6rem;
    margin-bottom: 0.4rem;
    font-family: monospace;
    font-size: 0.85rem;

    &:last-child {
        margin-bottom: 0;
    }
}

.option-text {
    color: $text-color;
    word-break: break-all;
}

.remove-btn {
    background: transparent;
    border: none;
    color: #e53935;
    font-size: 1.2rem;
    cursor: pointer;
    padding: 0 0.25rem;
    margin-left: 0.5rem;
    line-height: 1;
    transition: color 0.2s;

    &:hover {
        color: lighten(#e53935, 15%);
    }
}

.add-option-row {
    display: flex;
    align-items: center;
    gap: 0.25rem;
}

.option-input {
    background: rgba($darker-purple, 0.5);
    border: 1px solid $darker-purple;
    border-radius: 4px;
    padding: 0.5rem;
    color: $text-color;
    font-size: 0.85rem;
    outline: none;
    transition: border-color 0.2s;

    &:focus {
        border-color: $primary-color;
    }

    &::placeholder {
        color: $text-secondary;
    }
}

.key-input {
    flex: 1;
    min-width: 60px;
}

.value-input {
    flex: 1.5;
    min-width: 80px;
}

.full-input {
    flex: 1;
}

.equals-sign {
    color: $text-secondary;
    font-weight: bold;
    padding: 0 0.25rem;
}

.add-btn {
    background: $primary-color;
    border: none;
    color: white;
    width: 28px;
    height: 28px;
    border-radius: 4px;
    cursor: pointer;
    font-size: 1.1rem;
    font-weight: bold;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: background 0.2s;
    flex-shrink: 0;

    &:hover:not(:disabled) {
        background: lighten($primary-color, 10%);
    }

    &:disabled {
        opacity: 0.5;
        cursor: not-allowed;
    }
}

// Conflict Modal Styles
.modal-overlay {
    position: fixed;
    top: 0;
    left: 0;
    right: 0;
    bottom: 0;
    background: rgba(0, 0, 0, 0.8);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 1000;
    padding: 2rem;
}

.modal-content {
    background: $dark-bg;
    border: 2px solid $darker-purple;
    border-radius: 12px;
    padding: 2rem;
    max-width: 800px;
    width: 100%;
    max-height: 90vh;
    overflow-y: auto;
}

.conflict-modal {
    h3 {
        margin: 0 0 1rem 0;
        color: $text-color;
        font-size: 1.5rem;
        text-align: center;
    }

    .conflict-description {
        text-align: center;
        color: $text-secondary;
        margin-bottom: 2rem;
        line-height: 1.5;
    }
}

.conflict-options {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    gap: 1.5rem;
    align-items: start;
}

.conflict-option {
    background: rgba($darker-purple, 0.3);
    border: 1px solid $darker-purple;
    border-radius: 8px;
    padding: 1.5rem;
    text-align: center;

    h4 {
        margin: 0 0 1rem 0;
        color: $text-color;
        font-size: 1.1rem;
    }

    .options-preview {
        background: rgba(0, 0, 0, 0.4);
        border: 1px solid $darker-purple;
        border-radius: 6px;
        padding: 1rem;
        font-family: 'Fira Code', monospace;
        font-size: 0.85rem;
        color: $text-secondary;
        word-break: break-all;
        min-height: 60px;
        margin-bottom: 1rem;
        text-align: left;
    }

    .option-hint {
        margin: 0.75rem 0 0 0;
        font-size: 0.8rem;
        color: $text-secondary;
        font-style: italic;
    }
}

.conflict-divider {
    display: flex;
    align-items: center;
    justify-content: center;
    color: $text-secondary;
    font-weight: 600;
    font-size: 0.9rem;
    padding-top: 2rem;
}

.conflict-btn {
    width: 100%;
    padding: 0.75rem 1.5rem;
    border: none;
    border-radius: 6px;
    font-size: 1rem;
    font-weight: 500;
    cursor: pointer;
    transition: all 0.2s;

    &:disabled {
        opacity: 0.6;
        cursor: not-allowed;
    }

    &.protonbuddy-btn {
        background: $primary-color;
        color: white;

        &:hover:not(:disabled) {
            background: lighten($primary-color, 10%);
        }
    }

    &.steam-btn {
        background: $darker-purple;
        color: $text-color;
        border: 1px solid lighten($darker-purple, 20%);

        &:hover:not(:disabled) {
            background: lighten($darker-purple, 10%);
        }
    }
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

    .conflict-options {
        grid-template-columns: 1fr;
        gap: 1rem;
    }

    .conflict-divider {
        padding: 0.5rem 0;
    }

    .modal-overlay {
        padding: 1rem;
    }

    .modal-content {
        padding: 1.5rem;
    }
}
</style>
