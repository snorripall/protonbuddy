<script setup>
import { onMounted, ref, computed } from "vue";
import { useRouter } from "vue-router";
import { invoke } from "@tauri-apps/api/core";

const router = useRouter();
const games = ref([]);
const loading = ref(false);
const error = ref(null);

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
        launchOptions: game.launch_options || '',
        isOptimized: game.launch_options && game.launch_options.trim() !== '',
        coverUrl: `https://steamcdn-a.akamaihd.net/steam/apps/${game.id}/library_hero.jpg`
    }));
});

const loadGames = async () => {
    loading.value = true;
    error.value = null;

    try {
        const result = await invoke('scan_games', { forceRefresh: false });
        games.value = result;
    } catch (e) {
        console.error('Failed to load games:', e);
        error.value = (e && e.message) ? e.message : String(e);
    } finally {
        loading.value = false;
    }
};

const handleEdit = (game) => {
    router.push(`/games/${game.id}/edit`);
};

onMounted(() => {
    loadGames();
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
            <div class="cards-grid" role="grid" aria-label="Games list">
                <div
                    v-for="game in formattedGames"
                    :key="game.id"
                    class="game-card"
                    role="gridcell"
                    tabindex="0"
                    :aria-label="`Game: ${game.name}`"
                >
                    <div class="game-cover">
                        <span 
                            class="status-badge" 
                            :class="{ optimized: game.isOptimized }"
                        >
                            {{ game.isOptimized ? 'Optimized' : 'Unoptimized' }}
                        </span>
                        <img
                            :src="game.coverUrl"
                            :alt="`${game.name} cover`"
                            loading="lazy"
                            @error="$event.target.src = '/placeholder-game.png'"
                        />
                    </div>
                    <div class="game-info-row">
                        <h3>{{ game.name }}</h3>
                        <button 
                            class="edit-btn" 
                            @click="handleEdit(game)"
                        >
                            Edit
                        </button>
                    </div>
                </div>
            </div>
        </div>
    </div>
</template>

<style lang="scss" scoped>
@use 'sass:color';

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
    position: relative;

    img {
        width: 100%;
        height: 100%;
        object-fit: cover;
        display: block;
    }
}

.status-badge {
    position: absolute;
    top: 12px;
    left: 12px;
    padding: 6px 12px;
    border-radius: 4px;
    font-size: 0.75rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.5px;
    z-index: 1;
    background-color: #666;
    color: white;

    &.optimized {
        background-color: $secondary-color;
    }
}

.game-info-row {
    padding: 1rem;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 1rem;

    h3 {
        margin: 0;
        font-size: 1.1rem;
        color: white;
        line-height: 1.3;
        flex: 1;
    }
}

.edit-btn {
    background: $primary-color;
    border: none;
    color: white;
    padding: 0.5rem 1.25rem;
    border-radius: 6px;
    cursor: pointer;
    font-size: 0.9rem;
    font-weight: 500;
    transition: background 0.2s;
    white-space: nowrap;

    &:hover {
        background: color.adjust($primary-color, $lightness: 10%);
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
