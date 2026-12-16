"use client";

import { useQuery } from "@tanstack/react-query";
import { formatUnits } from "viem";
import { usePublicClient } from "wagmi";

import { vaultAbi } from "@/lib/abi";
import { config, isDeployed } from "@/lib/config";
import { shortAddress } from "@/lib/format";

type Operation = { type: string; compte: string; montant: string; bloc: number; transaction: string };

const LABELS: Record<string, string> = { depot: "Dépôt", retrait: "Retrait", rendement: "Rendement versé" };

type ApiEvent = { type_operation: string; compte: string; montant: string; bloc: number; transaction: string };

async function fromApi(): Promise<Operation[]> {
  const res = await fetch(`${config.apiUrl}/events?limit=15`, { cache: "no-store" });
  if (!res.ok) throw new Error(`API ${res.status}`);
  const rows = (await res.json()) as ApiEvent[];
  return rows.map((r) => ({ type: r.type_operation, compte: r.compte, montant: r.montant, bloc: r.bloc, transaction: r.transaction }));
}

export function Events() {
  const client = usePublicClient();

  const { data, isLoading } = useQuery({
    queryKey: ["operations"],
    enabled: isDeployed && Boolean(client),
    queryFn: async (): Promise<{ source: string; rows: Operation[] }> => {
      if (config.apiUrl) {
        try {
          return { source: "API de l'indexeur Rust", rows: await fromApi() };
        } catch {
          // L'API ne répond pas : lecture directe sur la chaîne.
        }
      }
      if (!client || !config.vault) return { source: "", rows: [] };
      const logs = await client.getContractEvents({
        address: config.vault,
        abi: vaultAbi,
        fromBlock: config.startBlock,
        toBlock: "latest",
      });
      const rows: Operation[] = [];
      for (const log of logs) {
        const bloc = Number(log.blockNumber);
        const transaction = log.transactionHash;
        if (log.eventName === "Deposit") {
          rows.push({ type: "depot", compte: log.args.owner ?? "", montant: formatUnits(log.args.assets ?? 0n, 6), bloc, transaction });
        } else if (log.eventName === "Withdraw") {
          rows.push({ type: "retrait", compte: log.args.owner ?? "", montant: formatUnits(log.args.assets ?? 0n, 6), bloc, transaction });
        } else if (log.eventName === "YieldDistributed") {
          rows.push({ type: "rendement", compte: log.args.from ?? "", montant: formatUnits(log.args.amount ?? 0n, 6), bloc, transaction });
        }
      }
      return { source: "lecture directe de la chaîne", rows: rows.reverse().slice(0, 15) };
    },
  });

  if (!isDeployed) return <div className="carte attente">Aucune opération tant que le coffre n&apos;est pas déployé.</div>;
  if (isLoading) return <div className="carte attente">Chargement des opérations…</div>;
  if (!data || data.rows.length === 0) return <div className="carte attente">Aucune opération pour le moment.</div>;

  return (
    <div className="carte">
      <table className="operations">
        <thead>
          <tr>
            <th>Opération</th>
            <th>Montant</th>
            <th>Compte</th>
            <th>Bloc</th>
          </tr>
        </thead>
        <tbody>
          {data.rows.map((r) => (
            <tr key={`${r.transaction}-${r.type}`}>
              <td>{LABELS[r.type] ?? r.type}</td>
              <td>{Number(r.montant).toLocaleString("fr-FR", { minimumFractionDigits: 2, maximumFractionDigits: 2 })} tEUR</td>
              <td>{shortAddress(r.compte)}</td>
              <td>
                <a href={`${config.explorer}/tx/${r.transaction}`} target="_blank" rel="noreferrer">
                  {r.bloc}
                </a>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="petit">Source : {data.source}.</p>
    </div>
  );
}
