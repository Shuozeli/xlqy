import { Center, Container, Loader, Text } from '@mantine/core';
import { useCallback, useEffect, useState } from 'react';
import { Dashboard } from './Dashboard';
import { connectLive, liveUrl, type LiveState } from './live';
import { loadReport, type ReportModel } from './report';

/** While the live socket is down, the report is fetched this often instead. */
const FALLBACK_POLL_MS = 30_000;

export function App() {
  const [report, setReport] = useState<ReportModel | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [live, setLive] = useState<LiveState>('connecting');
  const [refreshing, setRefreshing] = useState(false);
  const [nowMs, setNowMs] = useState(() => Date.now());

  const load = useCallback(async (refresh: boolean, signal?: AbortSignal) => {
    if (refresh) setRefreshing(true);
    try {
      setReport(await loadReport(refresh, signal));
      setError(null);
    } catch (e) {
      if (!signal?.aborted) setError(e instanceof Error ? e.message : String(e));
    } finally {
      setNowMs(Date.now());
      if (refresh) setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    const close = connectLive({
      url: liveUrl(window.location),
      onReport: (next) => {
        setReport(next);
        setError(null);
        setNowMs(Date.now());
      },
      onState: (state) => setLive(state),
    });
    const tick = window.setInterval(() => setNowMs(Date.now()), 5_000);
    return () => {
      close();
      window.clearInterval(tick);
    };
  }, []);

  // Without the socket, fall back to fetching the report.
  useEffect(() => {
    if (live === 'live') return;
    const controller = new AbortController();
    void load(false, controller.signal);
    const poll = window.setInterval(() => void load(false, controller.signal), FALLBACK_POLL_MS);
    return () => {
      controller.abort();
      window.clearInterval(poll);
    };
  }, [live, load]);

  return (
    <Container size="xl" py="md">
      {report ? (
        <Dashboard
          report={report}
          nowMs={nowMs}
          live={live}
          refreshing={refreshing}
          loadError={error}
          onRefresh={() => void load(true)}
        />
      ) : error ? (
        <Text c="red">读取失败：{error}</Text>
      ) : (
        <Center h={240}>
          <Loader />
        </Center>
      )}
    </Container>
  );
}
