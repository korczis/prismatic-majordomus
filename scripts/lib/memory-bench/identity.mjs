// Which Majordomus a run measured. The executable on PATH is often the shell launcher, which
// sources lib/*.sh at run time, so the launcher's own bytes do not say which knowledge layer
// answered. When the executable lives in a git work tree, its build is that tree's commit,
// with a digest of any uncommitted change under bin/, lib/ and share/ appended; otherwise it
// is the sha256 of the executable's bytes. report.groupKey never pools two builds.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const sha256 = (data) => createHash('sha256').update(data).digest('hex');

function git(args, cwd) {
  return execFileSync('git', args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
}

export function executableIdentity(executable) {
  let real = null;
  let digest = null;
  try {
    real = fs.realpathSync(executable);
    digest = sha256(fs.readFileSync(real));
  } catch {
    return { majordomus_sha256: null, majordomus_commit: null, majordomus_dirty: null,
      majordomus_build: null };
  }
  let commit = null;
  let dirty = null;
  try {
    const top = git(['rev-parse', '--show-toplevel'], path.dirname(real));
    commit = git(['rev-parse', 'HEAD'], top);
    const diff = git(['diff', 'HEAD', '--', 'bin', 'lib', 'share'], top);
    dirty = diff ? sha256(diff).slice(0, 12) : null;
  } catch {
    commit = null;
  }
  const build = commit ? (dirty ? `${commit}+${dirty}` : commit) : digest;
  return { majordomus_sha256: digest, majordomus_commit: commit, majordomus_dirty: dirty,
    majordomus_build: build };
}

// A path as a record may carry it: relative to this checkout when inside it, else with the
// home directory as `~`, so no record names the machine it ran on (scripts/ci/no-machine-paths).
export function portablePath(file, root, home = os.homedir()) {
  const rel = path.relative(root, file);
  if (rel && !rel.startsWith('..') && !path.isAbsolute(rel)) return rel;
  const underHome = home && (file === home || file.startsWith(`${home}${path.sep}`));
  return underHome ? `~${file.slice(home.length)}` : file;
}

// Text a record keeps verbatim (an error message naming the executable it ran) with the home
// directory written as `~`, for the same reason.
export function portableText(text, home = os.homedir()) {
  if (!home || typeof text !== 'string') return text;
  return text.split(`${home}${path.sep}`).join(`~${path.sep}`);
}
