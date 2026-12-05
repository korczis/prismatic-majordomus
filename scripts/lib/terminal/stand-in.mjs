// A stand-in for `majordomus mesh top` in terminal.test.mjs, written into the sandbox behind a
// shebang naming this node: its help (help.fixture beside the copy) names three panels, and
// every page it draws says what it was asked, the collection's time and how many pages the state
// directory has seen, so a test reads each frame's size, panel, depth and history back. 16
// colours are drawn as 256, which the generator must notice.
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

const args = process.argv.slice(2);
const said = args.join(' ');
if (said === '--version') {
  console.log('majordomus 0.0.0-test');
} else if (said === 'mesh top --help') {
  process.stdout.write(readFileSync(join(dirname(process.argv[1]), 'help.fixture'), 'utf8'));
} else {
  const env = process.env;
  const at = JSON.parse(readFileSync(env.MESHMON_REPLAY, 'utf8')).at;
  const seen = join(env.MESHMON_STATE, 'n');
  let n = 0;
  try { n = Number(readFileSync(seen, 'utf8')); } catch { /* a fresh state */ }
  writeFileSync(seen, String(n + 1));
  const e = String.fromCharCode(27);
  const c = env.COLORTERM ? `${e}[38;2;10;20;30m` : env.NO_COLOR ? '' : `${e}[38;5;196m`;
  process.stdout.write(`${c}${said} at=${at} seen=${n}${e}[0m\nsecond line\n`);
}
