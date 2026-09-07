/**
 * Vault paths are POSIX-style, vault-relative, and never absolute. These helpers
 * are for display and for building the *next* path to send to the host — the
 * host re-validates everything it receives, so nothing here is a security check.
 */

export function basename(path: string): string {
  const i = path.lastIndexOf('/');
  return i === -1 ? path : path.slice(i + 1);
}

export function dirname(path: string): string {
  const i = path.lastIndexOf('/');
  return i === -1 ? '' : path.slice(0, i);
}

export function joinRel(dir: string, name: string): string {
  return dir === '' ? name : `${dir}/${name}`;
}

export function extOf(path: string): string {
  const name = basename(path);
  const i = name.lastIndexOf('.');
  return i <= 0 ? '' : name.slice(i + 1).toLowerCase();
}

export function stemOf(path: string): string {
  const name = basename(path);
  const i = name.lastIndexOf('.');
  return i <= 0 ? name : name.slice(0, i);
}

/** Every ancestor directory of `path`, root first, excluding the path itself. */
export function ancestors(path: string): string[] {
  const parts = path.split('/').filter(Boolean);
  const out: string[] = [];
  let acc = '';
  for (const part of parts.slice(0, -1)) {
    acc = acc === '' ? part : `${acc}/${part}`;
    out.push(acc);
  }
  return out;
}

export function isMarkdown(path: string): boolean {
  return extOf(path) === 'md' || extOf(path) === 'markdown';
}

export function isHtml(path: string): boolean {
  const ext = extOf(path);
  return ext === 'html' || ext === 'htm';
}

/** Files NoteBrowse can open in the editor at all. */
export function isEditable(path: string): boolean {
  return [
    'md',
    'markdown',
    'html',
    'htm',
    'css',
    'txt',
    'json',
    'js',
    'ts',
    'yaml',
    'yml',
    'toml',
    'svg',
  ].includes(extOf(path));
}

/**
 * Turn an in-vault link written in a note into the vault path it points at.
 *
 * `from` is the note the link lives in, so `./sibling.md` means what the author
 * meant. A leading `/` is read as vault-relative, because a preview note has no
 * other root it could sensibly mean.
 *
 * Returns null for anything that is not an in-vault link — a scheme of any kind,
 * an empty target, or a `..` chain that climbs past the vault root. That last
 * case is not the security boundary (the host re-validates every path it is
 * given); it just keeps the UI from asking for something that cannot exist.
 */
export function resolveVaultHref(from: string, href: string): string | null {
  const target = href.split('#')[0]?.split('?')[0] ?? '';
  if (target === '' || /^[a-z][a-z0-9+.-]*:/i.test(target) || target.startsWith('//')) return null;

  const rooted = target.startsWith('/');
  const base = rooted ? [] : dirname(from).split('/').filter(Boolean);
  const out = [...base];
  for (const segment of target.split('/')) {
    if (segment === '' || segment === '.') continue;
    if (segment === '..') {
      if (out.length === 0) return null;
      out.pop();
      continue;
    }
    out.push(segment);
  }
  return out.length === 0 ? null : out.join('/');
}
