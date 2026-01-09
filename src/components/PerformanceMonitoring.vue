<template>
  <div>
    <h2>Performance Monitoring</h2>
    <select v-model="selectedGameId">
      <option value="">Select a game</option>
      <option v-for="game in games" :key="game.id" :value="game.id">
        {{ game.name }}
      </option>
    </select>
    <div v-if="selectedGameId">
      <canvas ref="chartCanvas"></canvas>
      <div v-if="changes.length > 0">
        <h3>Changes Detected</h3>
        <ul>
          <li v-for="(change, index) in changes" :key="index">
            {{ change }}
          </li>
        </ul>
      </div>
    </div>
  </div>
</template>

<script setup>
import { ref, onMounted, watch } from 'vue'
import { invoke } from '@tauri-apps/api/tauri'
import Chart from 'chart.js/auto'

const games = ref([])
const selectedGameId = ref('')
const changes = ref([])
const chartCanvas = ref(null)
let chart = null

onMounted(async () => {
  games.value = await invoke('scan_games')
})

watch(selectedGameId, async (newId) => {
  if (newId) {
    changes.value = await invoke('track_performance_changes', { gameId: newId })
    // Assume we have a command to get history for chart
    // For simplicity, not implemented
    if (chart) chart.destroy()
    // Create chart with sample data
    chart = new Chart(chartCanvas.value, {
      type: 'line',
      data: {
        labels: ['Session 1', 'Session 2', 'Session 3'],
        datasets: [{
          label: 'FPS',
          data: [60, 55, 58],
          borderColor: 'blue'
        }]
      }
    })
  }
})
</script>