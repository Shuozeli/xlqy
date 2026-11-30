// Providers: Mantine (system colour scheme; no inline <style>, see
// styles/mantine.css), toasts, confirm/prompt dialogs and the game driver.
import { createTheme, Drawer, MantineProvider, Modal } from '@mantine/core';
import { Notifications } from '@mantine/notifications';
import type { ReactNode } from 'react';
import type { GameDriver } from '../app/driver';
import { App } from './App';
import { DialogsProvider } from './feedback/dialogs';
import { DriverProvider } from './store/driver_context';

export const theme = createTheme({
  primaryColor: 'teal',
  fontFamily: "system-ui, -apple-system, 'PingFang SC', 'Noto Sans CJK SC', 'Microsoft YaHei', sans-serif",
  defaultRadius: 'md',
  components: {
    // react-remove-scroll-bar would inject a <style> element (blocked by the
    // strict CSP); the event-based scroll lock stays, the page overflow is
    // locked from app.css instead.
    Modal: Modal.extend({ defaultProps: { removeScrollProps: { removeScrollBar: false } } }),
    Drawer: Drawer.extend({ defaultProps: { removeScrollProps: { removeScrollBar: false } } }),
  },
});

export function Providers({ driver, children, env }: { readonly driver: GameDriver; readonly children: ReactNode; readonly env?: 'test' }) {
  return (
    <MantineProvider theme={theme} defaultColorScheme="auto" withCssVariables={false} withGlobalClasses={false} env={env}>
      <Notifications position="top-center" limit={3} zIndex={500} />
      <DriverProvider driver={driver}>
        <DialogsProvider>{children}</DialogsProvider>
      </DriverProvider>
    </MantineProvider>
  );
}

export function Root({ driver }: { readonly driver: GameDriver }) {
  return (
    <Providers driver={driver}>
      <App />
    </Providers>
  );
}
