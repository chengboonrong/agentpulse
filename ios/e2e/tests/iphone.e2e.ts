import { setTimeout as sleep } from 'node:timers/promises';
import { test } from '@e2e-dev/mobile';
import { expect } from 'e2e';

test('iPhone keeps the Macs list and pushes a Mac', async ({ device, screen }) => {
  await device.installApp();
  await device.openApp('io.github.chengboonrong.AgentPulse.phone', {
    relaunch: true,
    launchArguments: ['-AgentPulseFixture', 'macs'],
  });
  await device.setOrientation('portrait');

  await expect(screen.getByText('MacBook Pro')).toBeVisible();
  await screen.getByText('Studio').tap();
  await expect(screen.getByText('Sessions')).toBeVisible();
  const placeholder = screen.getByText('No Session Selected');
  await expect(placeholder).not.toBeVisible();
  // e2e 0.26 passes .not on the first clear read; as 0.23 did, require a full clear second.
  let clearSince = Date.now();
  do {
    await sleep(100);
    if (await placeholder.isVisible()) {
      await expect(placeholder).not.toBeVisible();
      clearSince = Date.now();
    }
  } while (Date.now() - clearSince < 1000);
});
