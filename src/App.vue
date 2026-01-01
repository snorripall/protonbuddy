<script setup>
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
</script>

<template>
    <main class="container">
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
</template>

<style>
html {
    background-color: #100d22;
    color: #ffffff;
    font-family: Inter, sans-serif;
    margin: 0;
    padding: 0;
}
a {
    color: #ffffff;
}
nav {
    width: 150px;
    background-color: #35295a;
}
button {
    background-color: #6e4afb;
}
</style>
