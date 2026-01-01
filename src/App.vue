<script setup>
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
</script>

<template>
    <main>
        <h1>Proton Buddy</h1>
        <div class="slogan">We optimize your games so you don’t have to.</div>
        <p>
            Proton Buddy uses the <strong>collective knowledge</strong> from
            ProtonDB to <strong>automatically</strong> configure your games the
            launch parameters for your games so that you can have a
            <strong>smooth experience</strong>.
        </p>
        <button class="find-games">Find all games</button>
    </main>
    <nav>
        <ul>
            <li><a href="#">Home</a></li>
            <li><a href="#">About</a></li>
            <li><a href="#">Contact</a></li>
        </ul>
    </nav>

    <div id="app">
        <main></main>
        <nav></nav>
    </div>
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
    font-weight: 300;  // Use light weight
}

.find-games {
    background-color: $primary-color;
    color: white;
    padding: 0.75rem 1.5rem;
    font-size: 1rem;
    margin-top: 1rem;
}
</style>
