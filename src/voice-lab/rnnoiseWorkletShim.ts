// AudioWorkletGlobalScope omits `location` and `self`, which Vite's worker bundler emits
// (`self.location.href`) when rewriting `import.meta.url` inside Emscripten's `rnnoise-sync.js` glue.
const scope = globalThis as { location?: { href: string }; self?: unknown };
if (typeof globalThis !== "undefined") {
  if (!scope.location) scope.location = { href: "" };
  if (typeof scope.self === "undefined") scope.self = globalThis;
}
