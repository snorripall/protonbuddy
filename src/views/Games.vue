<script setup>
import { onMounted, ref, computed } from "vue";
import { invoke } from "@tauri-apps/api/core";

const games = ref([]);
const loading = ref(false);
const error = ref(null);
const isRefreshing = ref(false);

const formatSize = (bytes) => {
    if (!bytes) return 'Unknown';
    const sizes = ['Bytes', 'KB', 'MB', 'GB'];
    const i = Math.floor(Math.log(bytes) / Math.log(1024));
    return Math.round(bytes / Math.pow(1024, i) * 100) / 100 + ' ' + sizes[i];
};

const formatDate = (timestamp) => {
    if (!timestamp) return 'Never';
    const date = new Date(timestamp * 1000);
    return date.toLocaleDateString();
};

const formattedGames = computed(() => {
    return games.value.map(game => ({
        id: game.id,
        name: game.name,
        path: game.path,
        size: game.size_on_disk ? formatSize(game.size_on_disk) : 'Unknown',
        playtime: game.playtime_minutes ? `${game.playtime_minutes} minutes` : 'Not played',
        lastPlayed: game.last_played ? formatDate(game.last_played) : 'Never',
        launchOptions: game.launch_options || 'None',
        coverUrl: `https://steamcdn-a.akamaihd.net/steam/apps/${game.id}/library_hero.jpg`
    }));
});

const loadGames = async (forceRefresh = false) => {
    if (forceRefresh) {
        isRefreshing.value = true;
    } else {
        loading.value = true;
    }
    error.value = null;
    
    try {
        const result = await invoke('scan_games', { forceRefresh });
        games.value = result;
    } catch (e) {
        console.error('Failed to load games:', e);
        error.value = e.message || 'Failed to load games';
    } finally {
        loading.value = false;
        isRefreshing.value = false;
    }
};

const handleGameSelect = (game) => {
    console.log('Selected game:', game.name);
};

const handleRefresh = () => {
    loadGames(true);
};

onMounted(() => {
    loadGames(false);
});
</script>

<template>
    <div class="games-page">
        <div class="header">
            <div>
                <h2>Games</h2>
                <p v-if="games.length > 0">Found {{ games.length }} games from Steam libraries.</p>
                <p v-else>List of all games the app has found from Steam libraries.</p>
            </div>
            <button 
                class="refresh-btn" 
                @click="handleRefresh" 
                :disabled="isRefreshing || loading"
                aria-label="Refresh games list"
            >
                {{ isRefreshing ? 'Refreshing...' : 'Refresh' }}
            </button>
        </div>

        <div v-if="loading && games.length === 0" class="loading-state" aria-live="polite" aria-busy="true">
            <p>Loading games...</p>
        </div>

        <div v-else-if="error" class="error-state" role="alert" aria-live="assertive">
            <p>Error loading games: {{ error }}</p>
        </div>

        <div v-else-if="formattedGames.length === 0" class="empty-state" role="status" aria-live="polite">
            <p>No games found. Make sure Steam is installed and games are available.</p>
        </div>

        <div v-else class="games-container">
            <div v-if="isRefreshing" class="refresh-indicator">
                <span>Refreshing game list...</span>
            </div>
            
            <div class="cards-grid" role="grid" aria-label="Games list">
                <div
                    v-for="game in formattedGames"
                    :key="game.id"
                    class="game-card"
                    role="gridcell"
                    tabindex="0"
                    :aria-label="`Game: ${game.name}`"
                    @keydown.enter="handleGameSelect(game)"
                >
                    <div class="game-cover">
                        <img
                            :src="game.coverUrl"
                            :alt="`${game.name} cover`"
                            loading="lazy"
                            @error="$event.target.src = '/placeholder-game.png'"
                        />
                    </div>
                    <div class="game-info">
                        <div class="game-header">
                            <h3>{{ game.name }}</h3>
                            <span class="game-id">ID: {{ game.id }}</span>
                        </div>
                        <div class="game-details">
                        <p class="game-path">
                            <strong>Path:</strong> {{ game.path.slice(-40) }}...
                        </p>
                        <p class="game-size">
                            <strong>Size:</strong> {{ game.size }}
                        </p>
                        <p class="game-playtime">
                            <strong>Playtime:</strong> {{ game.playtime }}
                        </p>
                        <p class="game-last-played">
                            <strong>Last Played:</strong> {{ game.lastPlayed }}
                        </p>
                        <div v-if="game.launchOptions !== 'None'" class="launch-options">
                            <strong>Launch Options:</strong>
                            <code>{{ game.launchOptions }}</code>
                        </div>
                    </div>
                    </div>
                </div>
            </div>
        </div>
    </div>
</template>

<style lang="scss" scoped>
.games-page {
    padding: 2rem;
    max-width: 1200px;
    margin: 0 auto;
}

.header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    margin-bottom: 1rem;

    h2 {
        margin: 0 0 0.5rem 0;
    }

    p {
        margin: 0;
        color: #666;
    }
}

.refresh-btn {
    background-color: #2a2a2a;
    color: white;
    border: 1px solid #444;
    padding: 0.5rem 1rem;
    border-radius: 4px;
    cursor: pointer;
    font-size: 0.9rem;
    transition: background-color 0.2s;

    &:hover:not(:disabled) {
        background-color: #3a3a3a;
    }

    &:disabled {
        opacity: 0.6;
        cursor: not-allowed;
    }
}

.loading-state,
.error-state,
.empty-state {
    text-align: center;
    padding: 2rem;
    color: #666;
    font-style: italic;
}

.error-state {
    color: #e53935;
}

.refresh-indicator {
    background-color: #2a2a2a;
    border: 1px solid #444;
    padding: 0.5rem 1rem;
    border-radius: 4px;
    margin-bottom: 1rem;
    text-align: center;
    color: #aaa;
}

.games-container {
    margin-top: 1rem;
}

.cards-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(320px, 1fr));
    gap: 1.5rem;
}

.game-card {
    background-color: #1a1a1a;
    border: 1px solid #333;
    border-radius: 8px;
    overflow: hidden;
    transition: border-color 0.2s, transform 0.2s;
    display: flex;
    flex-direction: column;

    &:hover {
        border-color: #555;
        transform: translateY(-2px);
    }
}

.game-cover {
    width: 100%;
    aspect-ratio: 16 / 9;
    background-color: #0d0d0d;
    overflow: hidden;

    img {
        width: 100%;
        height: 100%;
        object-fit: cover;
        display: block;
    }
}

.game-info {
    padding: 1rem;
    flex: 1;
    display: flex;
    flex-direction: column;
}

.game-header {
    margin-bottom: 0.75rem;

    h3 {
        margin: 0 0 0.25rem 0;
        font-size: 1.1rem;
        color: white;
        line-height: 1.3;
    }

    .game-id {
        font-size: 0.75rem;
        color: #666;
    }
}

.game-details {
    font-size: 0.9rem;

    p {
        margin: 0.3rem 0;
        color: #ccc;
    }
}

.launch-options {
    margin-top: 0.5rem;
    padding-top: 0.5rem;
    border-top: 1px solid #333;

    strong {
        color: white;
        display: block;
        margin-bottom: 0.25rem;
    }

    code {
        background-color: #333;
        padding: 0.3rem 0.5rem;
        border-radius: 4px;
        font-family: monospace;
        font-size: 0.8em;
        color: #e0e0e0;
        display: block;
        word-break: break-all;
    }
}

@media (max-width: 1024px) {
    .cards-grid {
        grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
        gap: 1rem;
    }
}

@media (max-width: 768px) {
    .games-page {
        padding: 1rem;
    }

    .header {
        flex-direction: column;
        gap: 1rem;
    }

    .cards-grid {
        grid-template-columns: 1fr;
    }

    .game-card {
        max-width: 100%;
    }
}
</style>
