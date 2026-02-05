import { defineStore } from 'pinia'
import { invoke } from '@tauri-apps/api/core'
import { Store } from '@tauri-apps/plugin-store'

const CACHE_KEY = 'games_cache'
const CACHE_TTL_MS = 5 * 60 * 1000 // 5 minutes

export const useGamesStore = defineStore('games', {
  state: () => ({
    games: [],
    loading: false,
    error: null,
    lastUpdated: null,
    store: null,
  }),

  getters: {
    hasGames: (state) => state.games.length > 0,
    isCacheStale: (state) => {
      if (!state.lastUpdated) return true
      return Date.now() - state.lastUpdated > CACHE_TTL_MS
    },
    getGameById: (state) => (id) => {
      return state.games.find(game => game.id === id)
    },
  },

  actions: {
    async initStore() {
      if (!this.store) {
        this.store = await Store.load('app-cache.json')
      }
    },

    async loadFromCache() {
      await this.initStore()
      const cached = await this.store.get(CACHE_KEY)
      if (cached) {
        this.games = cached.games || []
        this.lastUpdated = cached.lastUpdated || null
      }
    },

    async saveToCache() {
      await this.initStore()
      await this.store.set(CACHE_KEY, {
        games: this.games,
        lastUpdated: Date.now(),
      })
      await this.store.save()
    },

    async loadGames() {
      // Load from cache first for instant display
      await this.loadFromCache()
      
      // Then refresh in background if cache is stale or empty
      if (!this.hasGames || this.isCacheStale) {
        this.refreshGames()
      }
    },

    async refreshGames() {
      this.loading = true
      this.error = null
      
      try {
        const games = await invoke('scan_games')
        this.games = games
        this.lastUpdated = Date.now()
        await this.saveToCache()
      } catch (err) {
        this.error = err.message || 'Failed to load games'
        console.error('Error loading games:', err)
      } finally {
        this.loading = false
      }
    },

    clearCache() {
      this.games = []
      this.lastUpdated = null
      if (this.store) {
        this.store.delete(CACHE_KEY)
      }
    },
  },
})
