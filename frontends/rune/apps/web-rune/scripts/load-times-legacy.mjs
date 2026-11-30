// The legacy client's side of load-times.mjs (E8.4.4): the file the legacy page opens, and the click point of its box.
// Nodes are the ones of a Rune scene file (`{ id, type, name, parentId, x, y, w, h, fill, radius }`), added over REST with the
// token of the in-memory server that load-times.mjs started.

/** Add `nodes` to `file` as ops, parents before children, with a position key per parent. */
export async function seedLegacy(server, token, file, nodes) {
    const next = new Map();
    const ops = nodes.map((n, i) => {
        const parent = n.parentId ?? null;
        const index = next.get(parent) ?? 0;
        next.set(parent, index + 1);
        return { key: `seed-${i}`, command: { type: 'addNode', node: { ...n, parentId: parent, pos: `a${index}` } }, deps: [] };
    });
    const res = await fetch(`${server}/v1/files/${file}/tools/apply_commands`, {
        method: 'POST',
        headers: { 'content-type': 'application/json', authorization: `Bearer ${token}` },
        body: JSON.stringify({ ops }),
    });
    if (res.status !== 200) throw new Error(`seeding the legacy file was refused: ${res.status} ${await res.text()}`);
}

/** The centre, in page pixels, of the pixels near `hex` in the canvas of `page` (a screenshot decoded in the page), or null. */
export async function findBox(page, hex) {
    const b64 = (await page.screenshot()).toString('base64');
    const area = await page.locator('canvas').first().boundingBox();
    return page.evaluate(async ({ b64, hex, area }) => {
        const img = new Image();
        img.src = `data:image/png;base64,${b64}`;
        await img.decode();
        const c = document.createElement('canvas');
        c.width = img.width;
        c.height = img.height;
        const g = c.getContext('2d');
        g.drawImage(img, 0, 0);
        const d = g.getImageData(0, 0, c.width, c.height).data;
        const want = [1, 3, 5].map((i) => Number.parseInt(hex.slice(i, i + 2), 16));
        const scale = img.width / window.innerWidth;
        let x0 = 1e9, y0 = 1e9, x1 = -1, y1 = -1;
        for (let y = Math.floor(area.y * scale); y < (area.y + area.height) * scale; y += 1) {
            for (let x = Math.floor(area.x * scale); x < (area.x + area.width) * scale; x += 1) {
                const i = (y * c.width + x) * 4;
                if (Math.abs(d[i] - want[0]) < 7 && Math.abs(d[i + 1] - want[1]) < 7 && Math.abs(d[i + 2] - want[2]) < 7) {
                    x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x); y1 = Math.max(y1, y);
                }
            }
        }
        return x1 < 0 ? null : { x: (x0 + x1) / 2 / scale, y: (y0 + y1) / 2 / scale };
    }, { b64, hex, area });
}
