const { chromium } = require("playwright");
const { pathToFileURL } = require("url"),
  assert = require("node:assert/strict");
const dest = "docs/ui-next/",
  url = pathToFileURL(process.argv[2] || dest + "index.html").href;
(async () => {
  const b = await chromium.launch({
    headless: true,
    ...(process.env.CHROME_CHANNEL
      ? { channel: process.env.CHROME_CHANNEL }
      : {}),
  });
  try {
    const p = await b.newPage({ viewport: { width: 1440, height: 900 } });
    p.setDefaultTimeout(2500);
    const errors = [];
    p.on("request", (r) => {
      if (r.url().startsWith("http")) errors.push(r.url());
    });
    p.on("pageerror", (e) => errors.push(e.message));
    const click = (act) =>
      p
        .locator('button[data-act="' + act + '"]')
        .first()
        .click();
    const go = async (k) => {
      await p.goto("about:blank");
      await p.goto(url + "#" + k);
      await p.waitForSelector("button");
    };
    await go("home");
    assert(
      await p.evaluate(
        () =>
          document.images.length === 5 &&
          Array.from(document.images).every((im) => im.naturalWidth > 0),
      ),
    );
    await click("area:現場");
    assert.equal(await p.locator("article").count(), 2);
    await click("close");
    await click("map");
    await click("expand");
    assert.equal(await p.locator("article:visible").count(), 116);
    await p.selectOption("#level", "限用");
    assert.equal(await p.locator("article").count(), 5);
    await p.fill("#query", "113");
    assert.equal(await p.locator("article").count(), 1);
    await p.keyboard.press("Escape");
    await click("version:A");
    await p.fill("#name", "春日");
    await click("paint:5");
    await click("focus");
    assert(!(await p.locator("aside").count()));
    await click("focus");
    await click("switch");
    await click("version:B");
    assert.equal(await p.inputValue("#name"), "春日");
    await click("tool:thread");
    await p.selectOption("#pin", "1");
    await click("tool:review");
    assert.equal(await p.locator("#finish").count(), 0);
    await click("tool:thread");
    await p.selectOption("#pin", "4");
    await click("tool:line");
    await click("flip");
    await click("tool:review");
    await p.check("#verify");
    await click("finish");
    await click("close");
    await go("C");
    await click("filter");
    assert.equal(await p.locator(".job").count(), 2);
    await click("review");
    assert.equal(await p.locator("#finish").count(), 0);
    await click("close");
    await p.uncheck("#strict");
    await click("review");
    assert.match(await p.textContent("#finish"), /6 件/);
    await click("close");
    await click("row:3");
    await click("hold");
    await click("row:6");
    await click("shrink");
    assert.equal(await p.locator(".job").count(), 0);
    await click("review");
    assert.match(await p.textContent("#finish"), /8 件/);
    await click("close");
    await click("filter");
    await p.fill("#name", "測試名稱");
    assert.match(await p.textContent('[data-job="6"]'), /測試名稱/);
    await go("D");
    await click("pick:2");
    await click("paint:4");
    assert.equal(await p.locator("#c2 rect").getAttribute("fill"), "#ae4632");
    await go("E");
    await click("jump:1");
    await click("next");
    assert.match(await p.textContent("#count"), /1001/);
    await click("toggle");
    await p.waitForTimeout(170);
    await click("toggle");
    assert(+(await p.inputValue("#time")) > 1001);
    for (const width of [1440, 1240, 1024, 768, 390, 375]) {
      await p.setViewportSize({ width, height: width === 1024 ? 650 : 840 });
      for (let k of ["home", "A", "B", "C", "D", "E"]) {
        await p.evaluate((k) => change(k), k);
        const size = await p.evaluate(() => [
          document.documentElement.scrollWidth,
          innerWidth,
          ...[
            ...document.querySelectorAll(
              "aside,.board,.proof,.batch,header,nav",
            ),
          ]
            .filter((o) => o.scrollWidth > o.clientWidth + 2)
            .map((o) => [o.className, o.scrollWidth - o.clientWidth]),
        ]);
        assert.equal(size[0], width);
        assert.equal(size.length, 2, JSON.stringify({ width, k, size }));
      }
    }
    assert.deepEqual(errors, []);
    if (process.env.UI_SHOTS) {
      await p.setViewportSize({ width: 1440, height: 900 });
      for (const k of ["A", "B", "C", "D", "E", "home"]) {
        await go(k);
        await p.screenshot({ path: dest + k + ".png", fullPage: true });
      }
    }
    console.log("OK");
  } finally {
    await b.close();
  }
})();
