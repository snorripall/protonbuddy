<template>
  <div>
    <h2>Installed Steam Games</h2>
    <div v-if="loading">Loading games...</div>
    <div v-else-if="error">Error loading games: {{ error }}</div>
    <ul v-else-if="games.length > 0">
      <li v-for="game in games" :key="game.id">
        {{ game.name }}
      </li>
    </ul>
    <p v-else>No games found.</p>
  </div>
</template>

<script setup>
import { ref, onMounted } from 'vue'
import { invoke } from '@tauri-apps/api/tauri'

const games = ref([])
const loading = ref(true)
const error = ref(null)

onMounted(async () => {
  try {
    games.value = await invoke('scan_games')
  } catch (err) {
    error.value = err.message || 'Unknown error'
  } finally {
    loading.value = false
  }
})
</script>

<style scoped>
/* Add styles if needed */
</style>