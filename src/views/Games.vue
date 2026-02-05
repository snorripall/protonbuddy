<script setup>
import { onMounted, computed } from "vue";
import { useGamesStore } from "../stores/games";

const gamesStore = useGamesStore();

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

const games = computed(() => {
    return gamesStore.games.map(game => ({
        id: game.id,
        name: game.name,
        path: game.path,
        size: game.size_on_disk ? formatSize(game.size_on_disk) : 'Unknown',
        playtime: game.playtime_minutes ? `${game.playtime_minutes} minutes` : 'Not played',
        lastPlayed: game.last_played ? formatDate(game.last_played) : 'Never',
        launchOptions: game.launch_options || 'None'
    }));
});

const handleGameSelect = (game) => {
    console.log('Selected game:', game.name);
};

const handleRefresh = () => {
    gamesStore.refreshGames();
};

onMounted(() => {
    gamesStore.loadGames();
});
</script>

<template>
    <div class="games-page">
        <div class="header">
            <div>
                <h2>Games</h2>
                <p>List of all games the app has found from Steam libraries.</p>
            </div>
            <button 
                class="refresh-btn" 
                @click="handleRefresh" 
                :disabled="gamesStore.loading"
                aria-label="Refresh games list"
            >
                {{ gamesStore.loading ? 'Refreshing...' : 'Refresh' }}
            </button>
        </div>

        <div v-if="gamesStore.loading && !gamesStore.hasGames" class="loading-state" aria-live="polite" aria-busy="true">
            <p>Loading games...</p>
        </div>

        <div v-else-if="gamesStore.error" class="error-state" role="alert" aria-live="assertive">
            <p>Error loading games: {{ gamesStore.error }}</p>
        </div>

        <div v-else-if="games.length === 0" class="empty-state" role="status" aria-live="polite">
            <p>No games found. Make sure Steam is installed and games are available.</p>
        </div>

        <div v-else class="cards-grid" role="grid" aria-label="Games list">
            <div 
                v-for="game in games" 
                :key="game.id" 
                v-memo="[game.id, game.name]" 
                class="game-card" 
                role="gridcell" 
                tabindex="0" 
                :aria-label="`Game: ${game.name}`" 
                @keydown.enter="handleGameSelect(game)" 
                @keydown.space.prevent
            >
                <img src="/placeholder-game.svg" :alt="game.name + ' placeholder'" />
                <div class="game-info">
                    <h3>{{ game.name }}</h3>
                    <div class="game-details">
                        <p class="game-id">
                            <strong>ID:</strong> {{ game.id }}
                        </p>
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
                        <div class="launch-options">
                            <strong>Launch Options:</strong>
                            <code>{{ game.launchOptions }}</code>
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

.cards-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(350px, 1fr));
    gap: 1.5rem;
    margin-top: 1rem;
}

.game-card {
    background-color: #1a1a1a;
    border: 1px solid transparent;
    border-radius: 8px;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    height: 100%;

    img {
        width: 100%;
        height: 169px;
        object-fit: cover;
        background-color: #333;
    }
}

.game-info {
    padding: 1rem;
    flex: 1;
    display: flex;
    flex-direction: column;
    color: white;
}

h3 {
    margin: 0 0 0.5rem 0;
    font-size: 1.1rem;
    color: white;
}

.game-details {
    margin-top: 0.5rem;
    font-size: 0.9rem;
    flex: 1;

    p {
        margin: 0.3rem 0;
        color: white;
    }
}

.game-id,
.game-path,
.game-size,
.game-playtime,
.game-last-played {
    color: #ccc;
}

.launch-options {
    margin-top: 0.5rem;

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
        margin-top: 0.25rem;
    }
}

@media (max-width: 1024px) {
    .cards-grid {
        grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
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
        gap: 1rem;
    }

    .game-card {
        max-width: 100%;
    }

    .game-info {
        padding: 0.75rem;
    }

    h3 {
        font-size: 1rem;
    }

    .game-details p {
        font-size: 0.85rem;
    }
}

@media (max-width: 480px) {
    .games-page {
        padding: 0.75rem;
    }

    .game-info {
        padding: 0.5rem;
    }

    .game-card img {
        height: 120px;
    }

    .launch-options code {
        font-size: 0.75rem;
        padding: 0.2rem 0.4rem;
    }
}
</style>
