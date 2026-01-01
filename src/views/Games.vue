<script setup>
import { ref } from "vue";
import { generateParameterDescription } from "../utils/parameterParser";

const games = ref([
    {
        id: 730,
        title: "Counter-Strike 2",
        image: "https://cdn.akamai.steamstatic.com/steam/apps/730/header.jpg",
        proton: "Proton Experimental",
        parameters: "gamemoderun %command% --use-d3d11",
    },
    {
        id: 570,
        title: "Dota 2",
        image: "https://cdn.akamai.steamstatic.com/steam/apps/570/header.jpg",
        proton: "Proton 8.0",
        parameters: "gamemoderun %command% -vulkan",
    },
    {
        id: 578080,
        title: "PUBG: BATTLEGROUNDS",
        image: "https://cdn.akamai.steamstatic.com/steam/apps/578080/header.jpg",
        proton: "Proton GE (GloriousEggroll)",
        parameters: "gamemoderun %command% --no-sandbox",
    },
    {
        id: 440,
        title: "Team Fortress 2",
        image: "https://cdn.akamai.steamstatic.com/steam/apps/440/header.jpg",
        proton: "Proton 7.0",
        parameters: "gamemoderun %command% -high -noborder",
        parameterDescription:
            "Runs the game with GameMode, high priority, and borderless window mode",
    },
    {
        id: 70,
        title: "Half-Life",
        image: "https://cdn.akamai.steamstatic.com/steam/apps/70/header.jpg",
        proton: "Proton 6.3",
        parameters: "gamemoderun %command% -nojoy -heap 524288",
    },
    {
        id: 400,
        title: "Portal 2",
        image: "https://cdn.akamai.steamstatic.com/steam/apps/400/header.jpg",
        proton: "Proton Experimental",
        parameters: "gamemoderun %command% -novid -noborder",
    },
    {
        id: 362890,
        title: "DOOM",
        image: "https://cdn.akamai.steamstatic.com/steam/apps/362890/header.jpg",
        proton: "Proton GE (GloriousEggroll)",
        parameters: "gamemoderun %command% +com_skipIntroVideo 1",
    },
    {
        id: 271590,
        title: "Grand Theft Auto V",
        image: "https://cdn.akamai.steamstatic.com/steam/apps/271590/header.jpg",
        proton: "Proton 8.0",
        parameters:
            "gamemoderun %command% -screen-width 1920 -screen-height 1080",
    },
]);
</script>

<template>
    <div class="games-page">
        <h2>Games</h2>
        <p>List of all games the app has found. (Demo Steam data)</p>
        <div class="cards-grid">
            <div v-for="game in games" :key="game.id" class="game-card">
                <img :src="game.image" :alt="game.title" />
                <div class="game-info">
                    <h3>{{ game.title }}</h3>
                    <div class="game-details">
                        <p class="proton-info">
                            <strong>Proton:</strong> {{ game.proton }}
                        </p>
                        <div class="parameter-tags-container">
                            <strong style="color: white; margin-right: 0.5rem"
                                >Parameters:</strong
                            >
                            <span
                                v-for="(
                                    tag, index
                                ) in generateParameterDescription(
                                    game.parameters,
                                ).split('. ')"
                                :key="index"
                                class="parameter-tag"
                            >
                                {{ tag }}
                            </span>
                        </div>
                    </div>
                </div>
                <div class="parameters">
                    <code>{{ game.parameters }}</code>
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
}

.proton-info {
    margin: 0.3rem 0;
    color: white;
}

.parameters {
    background-color: #6e4afb;
    padding: 0.3rem;
    word-break: break-all;
}

.parameter-description {
    margin: 0;
    color: white;
    font-style: italic;
    font-size: 0.85rem;
}

code {
    background-color: #6e4afb;
    padding: 0.3rem 0.5rem;
    border-radius: 4px;
    font-family: monospace;
    font-size: 0.85em;
    color: #e0e0e0;
    display: inline-block;
}

/* Parameter tags styling */
.parameter-tag {
    display: inline-block;
    background-color: #6e4afb;
    color: white;
    padding: 0.2rem 0.5rem;
    border-radius: 12px;
    margin: 0.1rem;
    font-size: 0.8rem;
    font-weight: 500;
}

.parameter-tags-container {
    margin: 0.5rem 0;
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
}

@media (max-width: 768px) {
    .cards-grid {
        grid-template-columns: 1fr;
    }
}
</style>
