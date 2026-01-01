<script setup>
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { RouterView } from "vue-router";
</script>

<template>
    <main>
        <RouterView />
    </main>
    <nav>
        <ul>
            <li><router-link to="/games">Games</router-link></li>
            <li><router-link to="/libraries">Libraries</router-link></li>
            <li><router-link to="/settings">Settings</router-link></li>
        </ul>
    </nav>
</template>

<style lang="scss" scoped>
// Component-specific styles using global variables
// Note: html, body, and other global styles are now in main.scss

// Component-specific classes
.slogan {
    font-size: 1.2rem;
    color: $light-purple;
    margin-bottom: 1rem;
    font-style: italic;
    font-weight: 300; // Use light weight
}

.find-games {
    background-color: $primary-color;
    color: white;
    padding: 0.75rem 1.5rem;
    font-size: 1rem;
    margin-top: 1rem;
}
</style>
