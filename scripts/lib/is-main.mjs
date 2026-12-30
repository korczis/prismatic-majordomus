// Whether a module is the script node was started with.
//
//   if (isMain(import.meta.url)) main(process.argv.slice(2));
//
// Node resolves symlinks before it names a module, and leaves argv[1] as it was typed. Compared
// as they stand, the two differ whenever the path runs through a symlink, and the script then
// does nothing and exits 0: on macOS, where the temporary directory is behind /var ->
// /private/var, a site built in a clone there had no /docs/index.json and no Czech pages, and
// the build said ok (cases 486 and 489, nightly run 51937844794, 2026-12-26).
import { existsSync, realpathSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

export function isMain(url, script = process.argv[1]) {
  return Boolean(script) && existsSync(script) && realpathSync(script) === fileURLToPath(url);
}
