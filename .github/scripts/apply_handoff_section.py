# -*- coding: utf-8 -*-
"""Insert a pending handoff section into AI_HANDOFF.md and commit it.

Runs inside GitHub Actions on windows-latest, invoked by the handoff-doc
workflow. The pending section text lives in
docs/handoff_pending/sections/<section>.md, so it reaches the repository as a
small blob and the multi-megabyte AI_HANDOFF.md blob is only ever produced
server-side by the runner's git push (no 60s API upload window involved).
"""
import io
import os
import subprocess
import sys

ANCHOR = (
    '## 5. \u7ed9\u4e0b\u4e00\u4e2a AI \u7684\u5f00\u5c40\u63d0\u793a\u8bcd'
    '\uff08\u53ef\u76f4\u63a5\u590d\u5236\uff09'
)


def run(args):
    print('+', ' '.join(args))
    r = subprocess.run(args, check=False)
    if r.returncode != 0:
        raise SystemExit('command failed (%d): %s' % (r.returncode, ' '.join(args)))


def main():
    section = os.environ.get('SECTION', '').strip()
    title = os.environ.get('COMMIT_TITLE', '').strip()
    body = os.environ.get('COMMIT_BODY', '').strip()
    if not section or not title:
        raise SystemExit('SECTION and COMMIT_TITLE are required')

    pending = os.path.join('docs', 'handoff_pending', 'sections', section + '.md')
    handoff = 'AI_HANDOFF.md'
    s = io.open(handoff, encoding='utf-8').read()
    sec = io.open(pending, encoding='utf-8').read()
    print('handoff before  chars=%d bytes=%d' % (len(s), len(s.encode('utf-8'))))
    print('section         chars=%d bytes=%d' % (len(sec), len(sec.encode('utf-8'))))
    print('anchor count    %d' % s.count(ANCHOR))

    if s.count(ANCHOR) != 1:
        raise SystemExit('anchor must be unique, got %d' % s.count(ANCHOR))
    if (section + '.1') in s:
        raise SystemExit('section %s already present' % section)

    i = s.find(ANCHOR)
    out = s[:i] + sec.rstrip('\n') + '\n\n' + s[i:]
    io.open(handoff, 'w', encoding='utf-8', newline='').write(out)
    print('handoff after   chars=%d bytes=%d' % (len(out), len(out.encode('utf-8'))))
    print('delta           chars=%d' % (len(out) - len(s)))

    os.remove(pending)

    run(['git', 'config', 'user.name', 'github-actions[bot]'])
    run(['git', 'config', 'user.email', '41898282+github-actions[bot]@users.noreply.github.com'])
    run(['git', 'add', 'AI_HANDOFF.md', 'docs/handoff_pending'])
    args = ['git', 'commit', '-m', title]
    if body:
        args += ['-m', body]
    run(args)
    run(['git', 'rev-parse', 'HEAD'])
    run(['git', 'push', 'origin', 'HEAD:main'])


if __name__ == '__main__':
    main()
