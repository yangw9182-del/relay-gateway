# -*- coding: utf-8 -*-
"""Insert or append a pending handoff section into AI_HANDOFF.md and commit it.

Runs inside GitHub Actions on windows-latest, invoked by the handoff-doc
workflow. The pending section text lives in
docs/handoff_pending/sections/<section>.md, so it reaches the repository as a
small blob and the multi-megabyte AI_HANDOFF.md blob is only ever produced
server-side by the runner's git push (no 60s API upload window involved).
"""
import hashlib
import io
import os
import subprocess

ANCHOR = (
    '## 5. \u7ed9\u4e0b\u4e00\u4e2a AI \u7684\u5f00\u5c40\u63d0\u793a\u8bcd'
    '\uff08\u53ef\u76f4\u63a5\u590d\u5236\uff09'
)
# section -> (exact utf-8 bytes, exact git blob sha1) for append-mode checks
EXPECT = {
    '4.755': (8393389, '18ce69943177566fa7efa76b2b9e4a0541890d89'),
    '4.756': (8417245, '078edb0b096448e707f88d37c23f78cd6dabb84c'),
    '4.757': (8437542, 'b372a322ac307f8af4e2c424173ce21e57d60283'),
    '4.758': (8459562, '3d6ac8cc8ab87953d3d9c3fd83d06eca876d538f'),
    '4.759': (8473598, '25967a808e9a4ca14c260bf0f6fbaf226f958b32'),
    '4.760': (8489487, '7269ff7560a1fa6643ce3daff2d9b821a7a05529'),
    '4.761': (8508915, 'd91d660929f2413cff2f2ac1d962ee97e19212e6'),
    '4.762': (8522943, '107615daf77b2efc462b5f4aa5055fee6385d522'),
    '4.763': (8537100, 'ec8c20ac562ad3772a9a1793969cd2f799ad9302'),
    '4.764': (8556311, 'e9be69331e89a600d93380e8fd44daaf4914d271'),
    '4.765': (8571565, '2a62157b35579e19ed900735646e0e2f1899d2d8'),
    '4.766': (8586730, 'f1b4c84ec5bcd6bc9c779807b528e094820307c3'),
    '4.767': (8600234, '75c0af983b0f216db1d9f4eb0a6bacdc859a1c74'),
    '4.768': (8611578, '4c53bb2a7874c6c88bddde63d87717213e8addc4'),
    '4.769': (8626396, 'e1c81b91278e9442a8875a49706b5b0c07f00532'),
    '4.770': (8639730, '72d57336b4a2afbcca5f8ea6c85469dd45d655c4'),
    '4.771': (8655299, 'b3de7a41b15a523160b5c3c18e63b92452cfbb5a'),
    '4.772': (8671426, '55e270365c0c9a05db0ef61c7d3cc93c3e26682d'),
    '4.773': (8690506, '0c132279ebb7fed56ca2fa13dc13adb21f641467'),
    '4.774': (8709261, 'd5f10db4600e07cbf0972af1fa6f6dfefd363063'),
    '4.775': (8729563, 'b59e7e631cc24967b70f54576225ca1ec7118635'),
    '4.776': (8751940, '208536cc09cf251688e1ff4578180269708b7661'),
    '4.777': (8772777, '4090045e4c87457f4a58c00672e7eb377375a5c6'),
    '4.778': (8797049, '3ac24e9927802ba0a2a56a1cf4c7021d7b5d2c10'),
    '4.779': (8811845, 'b313426f131351c95690b14b6c7b292a8003f1e0'),
    '4.780': (8821495, 'e336e9b050f2cd81e146635f5b6b84040923c01f'),
    '4.781': (8837626, 'fa4a35d1f8dcfb772f8545b065d8bf96faa337ea'),
    '4.782': (8852911, '75c0f09b3cf9a3067db538c59a1cdf05b53aca0c'),
}


def run(args):
    print('+', ' '.join(args))
    r = subprocess.run(args, check=False)
    if r.returncode != 0:
        raise SystemExit('command failed (%d): %s' % (r.returncode, ' '.join(args)))


def blob_sha(data):
    h = hashlib.sha1()
    h.update(b'blob %d\x00' % len(data))
    h.update(data)
    return h.hexdigest()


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

    if (section + '.1') in s:
        raise SystemExit('section %s already present' % section)
    if s.count(ANCHOR) == 1:
        i = s.find(ANCHOR)
        out = s[:i] + sec.rstrip('\n') + '\n\n' + s[i:]
    elif s.count(ANCHOR) == 0 and os.environ.get('APPEND_MODE', '1') == '1':
        out = s + '\n' + sec
    else:
        raise SystemExit('anchor count %d unsupported' % s.count(ANCHOR))

    raw = out.encode('utf-8')
    sha = blob_sha(raw)
    print('handoff after   chars=%d bytes=%d blob=%s' % (len(out), len(raw), sha))
    exp = EXPECT.get(section)
    if exp is not None:
        if len(raw) != exp[0]:
            raise SystemExit('size mismatch %d != %d' % (len(raw), exp[0]))
        if sha != exp[1]:
            raise SystemExit('blob mismatch %s != %s' % (sha, exp[1]))
        print('expect ok       bytes=%d blob=%s' % exp)
    io.open(handoff, 'w', encoding='utf-8', newline='').write(out)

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
