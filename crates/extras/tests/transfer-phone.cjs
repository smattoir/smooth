// Optional browser integration test. Make playwright-core and its browsers available, then run
// cargo test -p smooth-extras transfer::tests::local_phone_check -- --ignored
// OPALINE_SCREENSHOTS can point to an existing directory for the phone previews.
const { chromium, webkit } = require('playwright-core');
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');

async function check(url, mode, browserName, locale) {
    const engine = browserName === 'webkit' ? webkit : chromium;
    const browser = await engine.launch({
        headless: true,
        executablePath: engine === chromium ? process.env.OPALINE_CHROMIUM : undefined,
    });
    try {
        const page = await browser.newPage({ viewport: { width: 390, height: 844 }, locale, acceptDownloads: true });
        const origin = new URL(url).origin;
        const errors = [];
        await page.route('**/*', route => new URL(route.request().url()).origin === origin ? route.continue() : route.abort());
        page.setDefaultTimeout(7500);
        page.on('pageerror', e => errors.push(e.message));
        await page.goto(url);
        assert.equal(page.url(), origin + '/');
        const button = page.locator('#action');
        if (mode.startsWith('receive')) {
            const picker = page.locator('#picker');
            await picker.waitFor({ state: 'visible' });
            const file = { name: 'Rivage.txt', mimeType: 'text/plain', buffer: Buffer.from('mobile-test') };
            await picker.setInputFiles([file, { ...file, name: 'rivage.txt' }]);
            assert.equal(await button.isVisible(), false);
            await picker.setInputFiles(mode === 'receive-batch'
                ? [file, { name: 'Été 🌿.txt', mimeType: 'text/plain', buffer: Buffer.from('unicode-test') },
                    { name: 'vide.bin', mimeType: 'application/octet-stream', buffer: Buffer.alloc(0) }]
                : file);
            await button.click();
        }
        await page.waitForFunction(() => document.querySelector('#code').textContent.length === 6);
        const digits = await page.locator('#code').textContent();
        assert.equal(digits, fs.readFileSync(0, 'utf8'));
        const screenshot = async suffix => {
            assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false);
            if (process.env.OPALINE_SCREENSHOTS) {
                await page.screenshot({path: path.join(process.env.OPALINE_SCREENSHOTS, 'transfer-phone-' + mode + suffix + '.png')});
            }
        };
        await screenshot('');
        if (mode.startsWith('send') || mode === 'cancel-batch') {
            const expected = mode === 'send' ? [['Forêt.txt', 'Opaline-test']]
                : mode === 'cancel-batch' ? [['Forêt.txt', 'Opaline-test']]
                    : [['Forêt.txt', 'Opaline-test'], ['Été 🌿.txt', 'unicode-test'], ['vide.bin', '']];
            for (const [name, contents] of expected) {
                const download = page.waitForEvent('download');
                await button.click();
                const d = await download;
                assert.equal(d.suggestedFilename(), name);
                assert.equal(fs.readFileSync(await d.path(), 'utf8'), contents);
            }
        }
        if (mode.startsWith('cancel')) {
            const response = page.waitForResponse(r => r.url() === origin + '/cancel');
            await page.locator('#cancel').click();
            assert.equal((await response).status(), 200);
        }
        const heading = mode.startsWith('send') ? 'Téléchargements lancés'
            : mode.startsWith('receive') ? 'Fichiers envoyés' : 'Transfer cancelled';
        await page.getByRole('heading', { name: heading }).waitFor();
        await screenshot('-end');
        assert.deepEqual(errors, []);
        console.log(engine.name(), mode, 'OK');
    } finally {
        await browser.close();
    }
}

check(...process.argv.slice(2)).catch(e => { console.error(e.message); process.exitCode = 1; });
