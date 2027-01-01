// The Flutter app (apps/flutter) on macOS: launched and captured as the native Mac app is
// (platforms/macos.mjs; the runner's MainFlutterWindow.swift writes the window on SIGUSR1), with its
// own goldens, and the same waits as Android for the core to go quiet before each capture.
import { execFileSync } from 'node:child_process';
import { MacApp } from './macos.mjs';

export const name = 'flutter_macos';
export const environment = `flutter-macos-${execFileSync('sw_vers', ['-productVersion'], { encoding: 'utf8' }).trim().split('.')[0]}`;

export async function open(spec) {
  const app = new MacApp(spec.flutterMacApp);
  app.waitsIdle = true;
  app.stageSettle = 4000;
  return app;
}
