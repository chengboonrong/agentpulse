import { execFile } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';
import { isAbsolute, join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { promisify } from 'node:util';
import { test } from '@e2e-dev/mobile';
import { expect } from 'e2e';

const bundleId = 'io.github.chengboonrong.AgentPulse.phone';

// Xcode 26's simctl io enumerate omits UI orientation. Ask the Debug harness
// for a new foreground scene sample, never a cached or inferred orientation.
async function sampleOrientation(path: string, expected: 'initial' | 'portrait') {
  // Allow the same cold start as the first UI assertion, but keep rotation bounded.
  const deadline = performance.now() + (expected === 'initial' ? 30_000 : 5_000);
  await writeFile(path, '?');
  let value: string;
  do {
    await delay(100);
    value = await readFile(path, 'utf8');
    if (value === '?') continue;
    if (value === 'portrait') return value;
    if (value === 'landscape' || value === 'upside-down') {
      if (expected === 'initial') return value;
    } else if (value !== 'unknown') {
      throw new Error(`Invalid iPhone orientation sample: ${value}`);
    }
    await writeFile(path, '?');
  } while (performance.now() < deadline);
  throw new Error(`Expected ${expected === 'portrait' ? 'portrait' : 'a foreground iPhone orientation'}, got ${value}`);
}

test('iPhone keeps the Macs list and pushes a Mac', async ({ device, screen }) => {
  await device.installApp();
  const launchArguments = ['-AgentPulseFixture', 'macs'];
  let path: string | undefined;
  if (process.env.AGENTPULSE_ORIENTATION_APP) {
    const key = randomUUID();
    const { stdout } = await promisify(execFile)('xcrun', [
      'simctl', 'get_app_container', device.unstable_raw.deviceId, bundleId, 'data',
    ], { timeout: 10_000 });
    if (!isAbsolute(stdout.trim())) throw new Error('Missing simulator data container');
    path = join(stdout.trim(), 'tmp', key);
    launchArguments.push('-AgentPulseOrientation', key);
  }
  await device.openApp(bundleId, { relaunch: true, launchArguments });

  // A normal local Debug build has no observer. Keep the verified XCTest
  // setter there, and skip it only on an explicit portrait reading.
  if (!path || (await sampleOrientation(path, 'initial')) !== 'portrait') await device.setOrientation('portrait');

  await expect(screen.getByText('MacBook Pro')).toBeVisible();
  if (path) {
    await sampleOrientation(path, 'portrait');
    await writeFile(path, 'done');
  }
  await screen.getByText('Studio').tap();
  await expect(screen.getByText('Sessions')).toBeVisible();
  await expect(screen.getByText('No Session Selected')).not.toBeVisible();
});
