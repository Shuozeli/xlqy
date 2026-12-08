import { Center, Container, Loader, Text } from '@mantine/core';
import { useCallback, useEffect, useState } from 'react';
import { Dashboard } from './Dashboard';
import { loadReport, type ReportModel } from './report';

/** How often the page asks for a fresh report (the server collects on its own schedule). */
const POLL_MS = 60_000;

export function App() {
  const [report, setReport] = useState<ReportModel | null>(null);
  const [error, setError] = useState<string | null>(null);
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
    const controller = new AbortController();
    void load(false, controller.signal);
    const poll = window.setInterval(() => void load(false, controller.signal), POLL_MS);
    const tick = window.setInterval(() => setNowMs(Date.now()), 30_000);
    return () => {
      controller.abort();
      window.clearInterval(poll);
      window.clearInterval(tick);
    };
  }, [load]);

  return (
    <Container size="xl" py="md">
      {report ? (
        <Dashboard
          report={report}
          nowMs={nowMs}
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
