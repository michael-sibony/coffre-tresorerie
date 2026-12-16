// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Script, console2} from "forge-std/Script.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {TimelockController} from "@openzeppelin/contracts/governance/TimelockController.sol";

import {TestEuro} from "../src/TestEuro.sol";
import {TreasuryVault} from "../src/TreasuryVault.sol";

/// @notice Déploie le stablecoin de test, le timelock et le coffre, puis amorce le coffre
///         (liste blanche de l'opérateur, premier dépôt, premier rendement).
/// @dev Variables : DEPLOYER_PRIVATE_KEY (obligatoire), TIMELOCK_DELAY en secondes (défaut 1 h
///      sur le réseau de test, 48 h recommandées en production).
contract Deploy is Script {
    uint256 internal constant FAUCET_CAP = 50_000_000e6;
    uint256 internal constant DEPOSIT_CAP = 1_000_000e6;
    uint256 internal constant SEED_DEPOSIT = 25_000e6;
    uint256 internal constant SEED_YIELD = 20e6;

    function run() external {
        uint256 pk = vm.envUint("DEPLOYER_PRIVATE_KEY");
        address operator = vm.addr(pk);
        uint256 delay = vm.envOr("TIMELOCK_DELAY", uint256(1 hours));
        uint256 startBlock = block.number;

        vm.startBroadcast(pk);
        TestEuro teur = new TestEuro(operator, FAUCET_CAP);

        address[] memory roles = new address[](1);
        roles[0] = operator;
        TimelockController timelock = new TimelockController(delay, roles, roles, address(0));

        TreasuryVault vault = new TreasuryVault(IERC20(address(teur)), address(timelock), operator, DEPOSIT_CAP);

        vault.setAllowed(operator, true);
        teur.mint(operator, 100_000e6);
        teur.approve(address(vault), type(uint256).max);
        vault.deposit(SEED_DEPOSIT, operator);
        vault.distributeYield(SEED_YIELD);
        vm.stopBroadcast();

        string memory key = "deploiement";
        vm.serializeUint(key, "chainId", block.chainid);
        vm.serializeUint(key, "startBlock", startBlock);
        vm.serializeUint(key, "timelockDelay", delay);
        vm.serializeAddress(key, "operator", operator);
        vm.serializeAddress(key, "token", address(teur));
        vm.serializeAddress(key, "timelock", address(timelock));
        string memory json = vm.serializeAddress(key, "vault", address(vault));
        string memory path = string.concat(vm.projectRoot(), "/deployments/", vm.toString(block.chainid), ".json");
        vm.writeJson(json, path);

        console2.log("tEUR     ", address(teur));
        console2.log("Timelock ", address(timelock));
        console2.log("Coffre   ", address(vault));
    }
}
