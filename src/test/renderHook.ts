/**
 * Harness mínimo para testar hooks React no jsdom, sem biblioteca extra: renderiza o hook dentro
 * de um componente de prova com `react-dom/client` e `act`. Use junto com
 * `// @vitest-environment jsdom` no topo do arquivo de teste.
 */
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

export function renderHook<P, R>(hook: (props: P) => R, initialProps: P) {
  const result = { current: undefined as unknown as R };
  const root = createRoot(document.createElement("div"));

  function Probe({ props }: { props: P }) {
    result.current = hook(props);
    return null;
  }

  act(() => {
    root.render(createElement(Probe, { props: initialProps }));
  });

  return {
    result,
    rerender(props: P) {
      act(() => {
        root.render(createElement(Probe, { props }));
      });
    },
    unmount() {
      act(() => {
        root.unmount();
      });
    },
  };
}

/** Promessa resolvida ou rejeitada manualmente, para controlar a ordem das respostas. */
export function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}
