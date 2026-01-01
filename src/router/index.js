import { createRouter, createWebHistory } from "vue-router";
import Games from "../views/Games.vue";
import Libraries from "../views/Libraries.vue";
import Settings from "../views/Settings.vue";

const router = createRouter({
  history: createWebHistory(import.meta.env.BASE_URL),
  routes: [
    { path: "/", redirect: "/games" },
    { path: "/games", component: Games },
    { path: "/libraries", component: Libraries },
    { path: "/settings", component: Settings },
  ],
});

export default router;
