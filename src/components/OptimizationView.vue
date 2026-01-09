<template>
  <div>
    <h2>Apply Launch Optimizations</h2>
    <div v-if="games.length === 0">
      <p>No games available. Please scan games first.</p>
    </div>
    <div v-else>
      <div v-for="game in games" :key="game.id" class="game-item">
        <input type="checkbox" v-model="selectedGames" :value="game.id" />
        <label>{{ game.name }}</label>
      </div>
      <button @click="applyOptimizations" :disabled="selectedGames.length === 0 || applying">
        {{ applying ? 'Applying...' : 'Apply Optimizations' }}
      </button>
      <p v-if="message">{{ message }}</p>
    </div>
  </div>
</template>

<script setup>
import { ref, onMounted } from 'vue'
import { invoke } from '@tauri-apps/api/tauri'

const games = ref([])
const selectedGames = ref([])
const applying = ref(false)
const message = ref('')

onMounted(async () => {
  try {
    games.value = await invoke('scan_games')
  } catch (error) {
    message.value = 'Failed to load games.'
  }
})

const applyOptimizations = async () => {
  if (!confirm(`Apply optimizations to ${selectedGames.value.length} selected games?`)) {
    return
  }
  applying.value = true
  message.value = ''
  try {
    for (const gameId of selectedGames.value) {
      await invoke('optimize_game', { gameId: gameId.toString() })
    }
    message.value = 'Optimizations applied successfully.'
    selectedGames.value = []
  } catch (error) {
    message.value = 'Failed to apply optimizations.'
  } finally {
    applying.value = false
  }
}
</script>

<style scoped>
.game-item {
  margin: 10px 0;
}
</style>