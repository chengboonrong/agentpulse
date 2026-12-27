import { execFile } from 'node:child_process';
import { setTimeout as delay } from 'node:timers/promises';
import { promisify } from 'node:util';
import { test } from '@e2e-dev/mobile';
import { expect } from 'e2e';

async function primaryOrientation(udid: string) {
  const { stdout, stderr } = await promisify(execFile)('xcrun', ['simctl', 'io', udid, 'enumerate'], { timeout: 10_000 });
  for (const [stream, report] of Object.entries({ stdout, stderr })) {
    const fields = new Set<string>();
    for (const line of report.split('\n')) {
      const field = line.trim().match(/^([a-zA-Z ()0-9_-]{1,48})\s*[:=]\s*(.*)$/);
      if (!field) continue;
      const [, key, value] = field;
      fields.add(/^(primary|integrated|internal|LCD|portrait|landscape( left| right)?|ambiguous|unknown|[0-9]{1,3})$/i.test(value) &&
        /orientation|rotation|name|class|screen type/i.test(key) ? key + '=' + value : key);
    }
    console.log(stream, [...fields].join(', '));
  }
  const primary = stdout.split(/^\s*Screen ID:/m).filter(screen => /^\s*Device Name: primary\s*$/m.test(screen));
  const orientations = primary.flatMap(screen => [...screen.matchAll(/^\s*UI Orientation: (.+)$/gm)]);
  if (primary.length !== 1 || orientations.length !== 1) throw new Error('Cannot identify primary iPhone UI orientation');
  return orientations[0][1].trim();
}

test('iPhone keeps the Macs list and pushes a Mac', async ({ device, screen }) => {
  await device.installApp();
  await device.openApp('io.github.chengboonrong.AgentPulse.phone', {
    relaunch: true,
    launchArguments: ['-AgentPulseFixture', 'macs'],
  });
  // The runner writes XCUIDevice.orientation even when already in portrait.
  const udid = device.unstable_raw.deviceId;
  const initial = await primaryOrientation(udid);
  console.log(`iPhone primary UI orientation at launch: ${initial}`);
  if (initial !== 'Portrait') await device.setOrientation('portrait');

  await expect(screen.getByText('MacBook Pro')).toBeVisible();
  const deadline = performance.now() + 3000;
  let current = await primaryOrientation(udid);
  while (current !== 'Portrait' && performance.now() < deadline) {
    await delay(100);
    current = await primaryOrientation(udid);
  }
  if (current !== 'Portrait') throw new Error(`Expected portrait iPhone UI, got ${current}`);
  await screen.getByText('Studio').tap();
  await expect(screen.getByText('Sessions')).toBeVisible();
  await expect(screen.getByText('No Session Selected')).not.toBeVisible();
});
