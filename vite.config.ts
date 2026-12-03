import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";

// In a plain browser the UI talks to the Rust dev server (`npm run dev-server`) through this proxy.
// Ports differ from boxoffice-viewer (1420/8787) and mail-viewer (1430/8797) so all three can run at once.
export default defineConfig({
  plugins: [vue()],
  clearScreen: false,
  server: {
    port: 1440,
    strictPort: true,
    proxy: { "/api": "http://127.0.0.1:8807" },
  },
  build: { target: "es2022" },
});
