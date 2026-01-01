import { createApp } from "vue";
import App from "./App.vue";

// Import global SCSS styles
import "./assets/styles/global.scss";
import router from "./router";

const app = createApp(App);
app.use(router);
app.mount("#app");
