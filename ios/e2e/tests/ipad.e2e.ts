import { test } from '@e2e-dev/mobile';
import { expect } from 'e2e';

const bundleId = 'io.github.chengboonrong.AgentPulse.phone';

test('portrait shows the first Mac beside an empty session column', async ({ device, screen }) => {
  await device.installApp();
  await device.openApp(bundleId, { relaunch: true, launchArguments: ['-AgentPulseFixture', 'macs'] });
  await device.setOrientation('portrait');

  await expect(screen.getByText('Studio')).toBeVisible();
  await expect(screen.getByText('No Session Selected')).toBeVisible();
});

test('landscape shows the Macs, the Mac and the chosen session side by side', async ({ device, screen }) => {
  await device.installApp();
  await device.openApp(bundleId, { relaunch: true, launchArguments: ['-AgentPulseFixture', 'macs'] });
  // Rotating from portrait reveals the sidebar even if the simulator started in landscape.
  await device.setOrientation('portrait');
  await device.setOrientation('landscape-left');

  await expect(screen.getByText('MacBook Pro')).toBeVisible();
  // Swipe on the Mac's Today card. The screen center can be in the session column.
  const today = screen.getByLabel('Today');
  const session = screen.getByText('agentpulse');
  await today.scrollUntilVisible(session, { momentum: 'fast' });
  await session.tap();
  await expect(screen.getByText('Running for')).toBeVisible();

  // Another Mac clears the session column.
  await screen.getByText('MacBook Pro').tap();
  const noSessions = screen.getByText('No live sessions');
  await today.scrollUntilVisible(noSessions, { direction: 'up', momentum: 'fast' });
  await expect(noSessions).toBeVisible();
  await expect(screen.getByText('No Session Selected')).toBeVisible();

  await device.setOrientation('portrait');
});
