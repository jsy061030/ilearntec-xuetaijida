import { defineConfig } from "vite";
import { sveltekit } from "@sveltejs/kit/vite";

// 开发时前端跑在 1420，接口和媒体代理转发到本机运行的 ilearn-desktop。
const backend = "http://127.0.0.1:17890";

export default defineConfig(() => ({
  plugins: [sveltekit()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
    proxy: {
      "/api": { target: backend, changeOrigin: false },
      "/media": { target: backend, changeOrigin: false },
    },
  },
}));
