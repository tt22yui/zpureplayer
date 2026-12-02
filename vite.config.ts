import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

/**
 * Vite 配置 —— 针对 Tauri 2 桌面端优化。
 *
 * 关键点：
 * - `port: 1420` + `strictPort`：与 tauri.conf.json 的 devUrl 保持一致，端口被占用时直接失败，
 *   避免 Tauri 连到错误的端口。
 * - `TAURI_DEV_HOST`：为未来真机/移动端调试预留（当前仅 Windows 桌面，不影响行为）。
 * - `envPrefix`：同时暴露 `VITE_` 与 `TAURI_ENV_` 前缀的环境变量给前端。
 * - `build.target`：Windows 使用 WebView2（Chromium 105+），其它平台按需降级。
 */
const devHost = process.env.TAURI_DEV_HOST;

export default defineConfig(() => {
  const isWindows = process.env.TAURI_ENV_PLATFORM === "windows";
  const isDebug = Boolean(process.env.TAURI_ENV_DEBUG);

  return {
    plugins: [react(), tailwindcss()],
    clearScreen: false,
    server: {
      port: 1420,
      strictPort: true,
      host: devHost || false,
      hmr: devHost
        ? {
            protocol: "ws",
            host: devHost,
            port: 1421,
          }
        : undefined,
      watch: {
        // src-tauri 的变化由 cargo 侧监听，避免 Vite 重复触发刷新
        ignored: ["**/src-tauri/**"],
      },
    },
    envPrefix: ["VITE_", "TAURI_ENV_"],
    build: {
      target: isWindows ? "chrome105" : "safari13",
      minify: isDebug ? (false as const) : ("esbuild" as const),
      sourcemap: isDebug,
    },
  };
});
