// Packs the upstream web app (packages/app) into the archive the CLI embeds, using upstream's own
// `buildAppArchive` (packages/cli/script/app-assets.ts): `vite build` with AFLYX_CHANNEL,
// VITE_AFLYX_SERVER_MODE=origin and VITE_AFLYX_VERSION, every non-.map file of dist brotli-compressed at
// quality 11, sorted, in the `app-archive.ts` format. The version is the one a release build passes: its tag's
// version, which is the checkout's `packages/cli/package.json` version (AFLYX_VERSION overrides it).
// Usage: bun build-web-ui.ts <upstream-checkout> <output> <channel>
import path from "node:path"

const [upstream, output, channel] = process.argv.slice(2)
if (!upstream || !output || !channel) throw new Error("usage: build-web-ui.ts <upstream-checkout> <output> <channel>")
const version: string =
  process.env.AFLYX_VERSION || (await Bun.file(path.resolve(upstream, "packages/cli/package.json")).json()).version
const { buildAppArchive } = await import(path.resolve(upstream, "packages/cli/script/app-assets.ts"))
const archive: Uint8Array = await buildAppArchive(channel, version)
await Bun.write(output, archive)
console.log(`wrote ${output} (${archive.length} bytes)`)
