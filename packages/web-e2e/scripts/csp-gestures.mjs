// What a person does in the editor, under the policy: select, edit a field, drag, undo, edit a text, open every dialog, menu, palette and
// tooltip, pick an image, export, import. A violation anywhere in a visit is a failure of that visit (`makeRunner.scene` asks after the
// body). The same gestures run on the Svelte pages and, with `?react=...`, on the React copies (loaded on demand), and the design
// pages and the error page are visited too.
import assert from 'node:assert/strict';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const REACT = 'feedback,layers,variables,properties,activity,manage,io,export,palette,canvas';

async function live(page, probe, until) {
  await page.waitForSelector('[data-testid=connection][data-state=live]', { timeout: 60_000 });
  return until('the frame is drawn', async () => { const p = await probe(page); return p.w > 300 ? p : null; });
}

const drag = async (page, from, to) => {
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move((from.x + to.x) / 2, (from.y + to.y) / 2, { steps: 4 });
  await page.mouse.move(to.x, to.y, { steps: 4 });
  await page.mouse.up();
};

/** The editor's gestures, in an order where each leaves the page as the next one needs it. */
async function editing({ page, check, until, probe, node, react }) {
  const frame = await live(page, probe, until);
  const at = (wx, wy) => ({ x: frame.x0 + wx * frame.s, y: frame.y0 + wy * frame.s });
  const say = (s) => (react ? `${s} (React copies)` : s);
  if (react) {
    await check('the panels and the canvas are the React copies', async () => {
      for (const sel of ['[data-testid=layers]', '[data-testid=properties]', '[role=application]']) {
        await until(`${sel} is drawn`, async () => (await page.locator(sel).count()) === 1);
        assert.equal(await page.evaluate((t) => Object.keys(document.querySelector(t) ?? {}).some((k) => k.startsWith('__reactFiber$')), sel), true, `${sel} was not drawn by React`);
      }
    });
  }
  await check(say('a click selects the rectangle and the Properties panel shows it'), async () => {
    const p = at(140, 100);
    await page.mouse.click(p.x, p.y);
    await until('the name field', async () => (await page.locator('[data-testid=prop-name]').inputValue()) === 'Rect');
  });
  await check(say('a number typed in the X field is one change on the server'), async () => {
    await page.fill('[data-testid=prop-x]', '65');
    await page.keyboard.press('Enter');
    await until('x is 65', async () => (await node('r1')).x === 65);
  });
  await check(say('dragging the rectangle moves it, and Control+Z takes the move back'), async () => {
    const before = (await node('r1')).x;
    const p = at(65 + 100, 100);
    await drag(page, p, { x: p.x + 60, y: p.y + 20 });
    await until('the move', async () => (await node('r1')).x > before);
    await page.keyboard.press('Control+z');
    await until('the move undone', async () => (await node('r1')).x === before);
  });
  await check(say('the command palette opens, takes text and closes'), async () => {
    await page.keyboard.press('Control+k');
    await page.locator('[data-testid=palette]').waitFor();
    await page.keyboard.type('frame');
    assert.ok((await page.locator('[data-testid=palette-option]').count()) >= 1);
    await page.keyboard.press('Escape');
    await page.locator('[data-testid=palette]').waitFor({ state: 'detached' });
  });
  await check(say('the shortcut sheet opens with a question mark and closes'), async () => {
    await page.locator('body').click({ position: { x: 5, y: 5 } }).catch(() => {});
    await page.keyboard.press('Shift+?');
    await page.getByRole('dialog').first().waitFor({ timeout: 5000 });
    await page.keyboard.press('Escape');
    await page.getByRole('dialog').first().waitFor({ state: 'detached' });
  });
  await check(say('the File menu and the zoom menu open (the popovers are placed with style set through the CSSOM) and close'), async () => {
    for (const id of ['file-menu', 'zoom']) {
      await page.locator(`[data-testid=${id}]`).first().click();
      await page.locator('[role=menu]').first().waitFor();
      await page.keyboard.press('Escape');
      await page.locator('[role=menu]').first().waitFor({ state: 'detached' });
    }
  });
  await check(say('a tooltip appears on hover'), async () => {
    await page.locator('[data-testid=tool-rectangle]').hover();
    await page.locator('[role=tooltip]').first().waitFor({ timeout: 5000 });
    await page.mouse.move(700, 600);
  });
  await check(say('the Activity tab opens and the Design tab comes back'), async () => {
    await page.locator('#right-tab-activity').click();
    await page.locator('[data-testid=activity]').waitFor();
    await page.locator('#right-tab-design').click();
  });
  await check(say('Variables: Import takes a style sheet, Manage and Export variables open as dialogs, a download and a copy are made'), async () => {
    await page.locator('[data-testid=var-import]').click();
    await page.locator('[data-testid=import-vars-dialog]').waitFor();
    await page.fill('[data-testid=import-vars-text]', ':root { --brand: #ff0000; }');
    await page.locator('[data-testid=import-vars-import]').click();
    await page.locator('[data-testid=import-vars-result]').waitFor();
    await page.keyboard.press('Escape');
    await page.locator('[data-testid=import-vars-dialog]').waitFor({ state: 'detached' });
    await page.locator('[data-testid=var-manage]').click();
    await page.locator('[data-testid=manage-dialog]').waitFor();
    await page.keyboard.press('Escape');
    await page.locator('[data-testid=manage-dialog]').waitFor({ state: 'detached' });
    await page.locator('[data-testid=var-export]').click();
    await page.locator('[data-testid=export-vars-dialog]').waitFor();
    assert.match(await page.locator('[data-testid=export-vars-code]').innerText(), /brand/);
    const [download] = await Promise.all([page.waitForEvent('download'), page.locator('[data-testid=export-vars-download]').click()]);
    assert.equal(download.suggestedFilename(), 'variables.css');
    await page.locator('[data-testid=export-vars-copy]').click();
    await page.locator('[data-testid=export-vars-said]').waitFor();
    await page.keyboard.press('Escape');
  });
  await check(say('Export: the frame is selected from the Layers panel, the dialog shows the HTML, and Download and Copy work'), async () => {
    await page.locator('[data-testid=layer][data-id="page"] button').last().click();
    await page.locator('[data-testid=export-section-html]').click();
    await page.locator('[data-testid=export-dialog]').waitFor();
    await until('the code', async () => (await page.locator('[data-testid=export-code]').innerText()).length > 20);
    const [download] = await Promise.all([page.waitForEvent('download'), page.locator('[data-testid=export-download]').click()]);
    assert.ok(download.suggestedFilename().length > 0);
    await page.locator('[data-testid=export-copy]').click();
    await page.locator('[data-testid=export-said]').waitFor();
    await page.keyboard.press('Escape');
    await page.locator('[data-testid=export-dialog]').waitFor({ state: 'detached' });
  });
  await check(say('a double click on the text opens the text editor, and Control+Enter commits one change'), async () => {
    const p = at(120, 220);
    await page.mouse.dblclick(p.x, p.y);
    const field = page.locator('[data-testid=text-editor]');
    await field.waitFor({ state: 'visible', timeout: 5000 });
    await field.fill('Edited under the policy');
    await page.keyboard.press('Control+Enter');
    await until('the text on the server', async () => (await node('t1')).text === 'Edited under the policy');
  });
  await check(say('the image picker lists the workspace images, their thumbnails load, and a choice becomes the fill'), async () => {
    const p = at(140, 100);
    await page.mouse.click(p.x, p.y);
    await until('the rectangle is selected', async () => (await page.locator('[data-testid=prop-name]').inputValue()) === 'Rect');
    await page.locator('[data-testid=prop-fill-type]').getByRole('radio', { name: 'Image', exact: true }).click();
    await page.locator('[data-testid=image-picker]').waitFor();
    await until('a tile', async () => (await page.locator('[data-testid=image-tile]').count()) >= 1);
    await until('the thumbnail is decoded', async () => page.locator('[data-testid=image-picker] img').first().evaluate((i) => i.complete && i.naturalWidth > 0));
    await page.locator('[data-testid=image-tile]').first().click();
    await until('the image is the fill', async () => (await node('r1')).image?.assetId?.length === 64);
  });
  await sleep(300);
}

export async function gestures(ctx, run) {
  await run.scene('editor gestures (Svelte copies)', '/', (s) => editing({ ...s, probe: run.probe, node: run.node, react: false }));
  await run.scene('editor gestures (React copies)', `/?react=${REACT}`, (s) => editing({ ...s, probe: run.probe, node: run.node, react: true }));

  for (const [url, sel] of [
    ['/?tokens', 'body'],
    ['/?states', '[data-testid=states], main, body'],
    ['/?layout', '[data-testid=toolbar]'],
    ['/?states&react', 'body'],
  ]) {
    await run.scene(`design page ${url}`, url, async ({ page, check }) => {
      await check(`${url} draws and settles`, async () => {
        await page.locator(sel).first().waitFor({ timeout: 20_000 });
        await page.evaluate(() => document.fonts.ready);
        await sleep(1500);
        assert.ok((await page.locator('#app *').count()) > 5, 'the page drew nothing');
      });
    });
  }
  await run.scene('the layout page: palette, menus and a frame preset', '/?layout', async ({ page, check }) => {
    await check('Control+K, the frame menu and a preset work on the layout page', async () => {
      await page.waitForSelector('[data-testid=toolbar]');
      await page.keyboard.press('Control+k');
      await page.locator('[data-testid=palette]').waitFor();
      await page.keyboard.press('Escape');
      await page.click('[data-testid=frame-presets]');
      await page.click('[data-testid=preset-a4]');
      await page.locator('[data-testid=demo-frame]').first().waitFor();
    });
  });

  await run.scene('the error page (a load the server answers 500)', '/', async ({ page, check }) => {
    await check('a failed load shows the error page and Try again is there', async () => {
      await page.locator('[data-testid=error-page]').waitFor({ timeout: 30_000 });
      assert.ok(await page.getByRole('button').first().isVisible());
    });
  }, { before: () => ctx.setFault(500), after: () => ctx.setFault(null) });
}
