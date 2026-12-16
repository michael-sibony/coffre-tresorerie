import deployment from "@/config/deployment.json";

type Address = `0x${string}`;

const ZERO: Address = "0x0000000000000000000000000000000000000000";

function address(value: string | undefined): Address {
  return value && /^0x[0-9a-fA-F]{40}$/.test(value) ? (value as Address) : ZERO;
}

/** Adresses lues dans deployment.json, que le déploiement met à jour. */
export const config = {
  chainId: deployment.chainId,
  startBlock: BigInt(deployment.startBlock),
  timelockDelay: deployment.timelockDelay,
  token: address(deployment.token),
  vault: address(deployment.vault),
  timelock: address(deployment.timelock),
  operator: address(deployment.operator),
  rpcUrl: process.env.NEXT_PUBLIC_RPC_URL ?? "https://ethereum-sepolia-rpc.publicnode.com",
  apiUrl: process.env.NEXT_PUBLIC_API_URL ?? "",
  explorer: "https://sepolia.etherscan.io",
  github: "https://github.com/michael-sibony/coffre-tresorerie",
  contact: "contact@ascendia-agence.fr",
} as const;

export const isDeployed = config.vault !== ZERO && config.token !== ZERO;
