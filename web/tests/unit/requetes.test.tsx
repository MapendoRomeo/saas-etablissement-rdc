import { act, renderHook, waitFor } from "@testing-library/react";
import { QueryClientProvider } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  creerClientRequetes,
  useEcriture,
  useLecture,
} from "@/lib/api/requetes";
import { simulerApi } from "../aide/ecran";

afterEach(() => vi.unstubAllGlobals());

function enveloppe() {
  const client = creerClientRequetes();
  return function Enveloppe({ children }: { children: ReactNode }) {
    return (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    );
  };
}

describe("useLecture", () => {
  it("suspend la lecture tant que le chemin est inconnu", () => {
    const appels = simulerApi({});
    const { result } = renderHook(() => useLecture(null), {
      wrapper: enveloppe(),
    });
    expect(result.current.isPending).toBe(true);
    expect(appels).not.toHaveBeenCalled();
  });

  it("ne réessaie pas une erreur métier", async () => {
    const appels = simulerApi({
      "GET /students/1": { statut: 404, corps: { code: "NOT_FOUND" } },
    });
    const { result } = renderHook(() => useLecture("/students/1"), {
      wrapper: enveloppe(),
    });
    await waitFor(() => expect(result.current.isError).toBe(true));
    expect(result.current.error).toMatchObject({
      statut: 404,
      message: "Cet élément est introuvable ou n'existe plus.",
    });
    expect(appels).toHaveBeenCalledOnce();
  });
});

describe("useEcriture", () => {
  it("ne relit que les lectures du préfixe invalidé", async () => {
    const appels = simulerApi({
      "GET /finance/invoices": { corps: { items: [] } },
      "GET /finance-archive": { corps: { items: [] } },
      "GET /students": { corps: { items: [] } },
      "POST /finance/payments": { statut: 201, corps: {} },
    });
    const { result } = renderHook(
      () => ({
        factures: useLecture("/finance/invoices"),
        voisin: useLecture("/finance-archive"),
        eleves: useLecture("/students"),
        payer: useEcriture<object>({
          chemin: "/finance/payments",
          invalide: ["/finance"],
        }),
      }),
      { wrapper: enveloppe() },
    );
    await waitFor(() => expect(result.current.eleves.isSuccess).toBe(true));
    await waitFor(() => expect(result.current.voisin.isSuccess).toBe(true));
    await act(() => result.current.payer.mutateAsync({}));
    const lectures = (chemin: string) =>
      appels.mock.calls.filter(([a]) => a.chemin === chemin).length;
    await waitFor(() => expect(lectures("/finance/invoices")).toBe(2));
    expect(lectures("/finance-archive")).toBe(1);
    expect(lectures("/students")).toBe(1);
  });

  it("garde la clé d'idempotence d'une saisie dont l'issue est inconnue", async () => {
    const issues = [503, 422, 201, 201];
    const cles: (string | null)[] = [];
    simulerApi({
      "POST /finance/payments": ({ entetes }) => {
        cles.push(entetes.get("Idempotency-Key"));
        return { statut: issues.shift(), corps: { code: "X", message: "x" } };
      },
    });
    const { result } = renderHook(
      () =>
        useEcriture<{ montant: number }>({
          chemin: "/finance/payments",
          idempotente: true,
        }),
      { wrapper: enveloppe() },
    );
    const envoyer = (montant: number) =>
      act(async () => {
        await result.current.mutateAsync({ montant }).catch(() => undefined);
      });

    await envoyer(10); // coupure : le paiement a peut-être été enregistré
    await envoyer(10); // même saisie, même clé ; l'API la refuse
    await envoyer(10); // refus connu : nouvelle tentative, nouvelle clé
    await envoyer(20); // autre paiement
    expect(cles[1]).toBe(cles[0]);
    expect(cles[2]).not.toBe(cles[1]);
    expect(cles[3]).not.toBe(cles[2]);
    expect(cles.every((cle) => /^[\w-]{8,128}$/.test(cle ?? ""))).toBe(true);
  });
});
