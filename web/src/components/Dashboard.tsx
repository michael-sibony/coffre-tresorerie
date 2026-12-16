"use client";

import { useReadContracts } from "wagmi";

import { vaultAbi, tokenAbi } from "@/lib/abi";
import { config, isDeployed } from "@/lib/config";
import { amount, sharePrice } from "@/lib/format";

export function Dashboard() {
  const vault = { address: config.vault, abi: vaultAbi } as const;
  const { data, isError } = useReadContracts({
    allowFailure: false,
    contracts: [
      { ...vault, functionName: "totalAssets" },
      { ...vault, functionName: "totalSupply" },
      { ...vault, functionName: "decimals" },
      { ...vault, functionName: "depositCap" },
      { ...vault, functionName: "paused" },
      { address: config.token, abi: tokenAbi, functionName: "decimals" },
    ],
    query: { enabled: isDeployed },
  });

  if (!isDeployed) {
    return (
      <div className="carte attente">
        Les contrats sont en cours de déploiement sur Sepolia. Le code, les tests et la documentation sont déjà en ligne
        sur <a href={config.github}>GitHub</a>.
      </div>
    );
  }
  if (isError) return <div className="carte attente">Lecture de la blockchain impossible pour le moment.</div>;

  const [totalAssets, totalSupply, shareDecimals, depositCap, paused, assetDecimals] = data ?? [];
  const price =
    totalAssets !== undefined && totalSupply !== undefined && shareDecimals !== undefined && assetDecimals !== undefined
      ? sharePrice(totalAssets, totalSupply, assetDecimals, shareDecimals)
      : undefined;
  const ad = assetDecimals ?? 6;
  const growth = price !== undefined ? (Number(price) / 10 ** ad - 1) * 100 : undefined;

  return (
    <div className="grille-4">
      <div className="kpi">
        <span>Encours</span>
        <b>{amount(totalAssets, ad)} tEUR</b>
      </div>
      <div className="kpi">
        <span>Prix de la part</span>
        <b>{amount(price, ad, 6)} tEUR</b>
      </div>
      <div className="kpi">
        <span>Rendement depuis l&apos;ouverture</span>
        <b>{growth === undefined ? "…" : `+${growth.toLocaleString("fr-FR", { maximumFractionDigits: 3 })} %`}</b>
      </div>
      <div className="kpi">
        <span>État</span>
        <b>{paused === undefined ? "…" : paused ? "En pause" : "Ouvert"}</b>
        <small>Plafond {amount(depositCap, ad, 0)} tEUR</small>
      </div>
      <p className="adresses">
        Coffre{" "}
        <a href={`${config.explorer}/address/${config.vault}`} target="_blank" rel="noreferrer">
          {config.vault}
        </a>
        <br />
        Stablecoin de test{" "}
        <a href={`${config.explorer}/address/${config.token}`} target="_blank" rel="noreferrer">
          {config.token}
        </a>
        <br />
        Timelock{" "}
        <a href={`${config.explorer}/address/${config.timelock}`} target="_blank" rel="noreferrer">
          {config.timelock}
        </a>
      </p>
    </div>
  );
}
