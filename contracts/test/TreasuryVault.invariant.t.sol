// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {TimelockController} from "@openzeppelin/contracts/governance/TimelockController.sol";

import {TestEuro} from "../src/TestEuro.sol";
import {TreasuryVault} from "../src/TreasuryVault.sol";

/// @dev Joue des suites aléatoires de dépôts, retraits, transferts et versements de rendement.
contract VaultHandler is Test {
    TestEuro internal immutable teur;
    TreasuryVault internal immutable vault;
    address internal immutable operator;
    address[] internal actors;

    uint256 public totalDeposited;
    uint256 public totalWithdrawn;
    uint256 public totalYield;

    constructor(TestEuro teur_, TreasuryVault vault_, address operator_, address[] memory actors_) {
        teur = teur_;
        vault = vault_;
        operator = operator_;
        actors = actors_;
    }

    function actorsList() external view returns (address[] memory) {
        return actors;
    }

    function deposit(uint256 actorSeed, uint256 amount) external {
        address who = actors[actorSeed % actors.length];
        uint256 max = vault.maxDeposit(who);
        uint256 balance = teur.balanceOf(who);
        if (max == 0 || balance == 0) return;
        amount = bound(amount, 1, max < balance ? max : balance);
        vm.prank(who);
        vault.deposit(amount, who);
        totalDeposited += amount;
    }

    function redeem(uint256 actorSeed, uint256 shares) external {
        address who = actors[actorSeed % actors.length];
        uint256 max = vault.maxRedeem(who);
        if (max == 0) return;
        shares = bound(shares, 1, max);
        vm.prank(who);
        totalWithdrawn += vault.redeem(shares, who, who);
    }

    function transferShares(uint256 fromSeed, uint256 toSeed, uint256 shares) external {
        address from = actors[fromSeed % actors.length];
        address to = actors[toSeed % actors.length];
        uint256 balance = vault.balanceOf(from);
        if (balance == 0) return;
        shares = bound(shares, 1, balance);
        vm.prank(from);
        require(vault.transfer(to, shares), "transfert refuse");
    }

    function distributeYield(uint256 amount) external {
        uint256 max = (vault.totalAssets() * vault.MAX_YIELD_BPS()) / 10_000;
        if (max == 0) return;
        vm.warp(block.timestamp + 1 days);
        amount = bound(amount, 1, max);
        vm.prank(operator);
        vault.distributeYield(amount);
        totalYield += amount;
    }
}

contract TreasuryVaultInvariantTest is Test {
    TestEuro internal teur;
    TreasuryVault internal vault;
    VaultHandler internal handler;
    address internal operator = makeAddr("operateur");

    function setUp() public {
        teur = new TestEuro(address(this), 0);
        address[] memory roles = new address[](1);
        roles[0] = operator;
        TimelockController timelock = new TimelockController(2 days, roles, roles, address(0));
        vault = new TreasuryVault(IERC20(address(teur)), address(timelock), operator, 10_000_000e6);

        address[] memory actors = new address[](3);
        actors[0] = makeAddr("entreprise-a");
        actors[1] = makeAddr("entreprise-b");
        actors[2] = makeAddr("entreprise-c");

        vm.startPrank(operator);
        for (uint256 i; i < actors.length; ++i) {
            vault.setAllowed(actors[i], true);
        }
        vm.stopPrank();

        for (uint256 i; i < actors.length; ++i) {
            teur.mint(actors[i], 1_000_000e6);
            vm.prank(actors[i]);
            teur.approve(address(vault), type(uint256).max);
        }
        teur.mint(operator, 1_000_000e6);
        vm.prank(operator);
        teur.approve(address(vault), type(uint256).max);

        handler = new VaultHandler(teur, vault, operator, actors);
        targetContract(address(handler));
    }

    /// @notice Les parts émises sont exactement celles détenues par les entreprises.
    function invariant_PartsEgalesALaSommeDesSoldes() public view {
        address[] memory actors = handler.actorsList();
        uint256 sum;
        for (uint256 i; i < actors.length; ++i) {
            sum += vault.balanceOf(actors[i]);
        }
        assertEq(sum, vault.totalSupply());
    }

    /// @notice Le coffre peut toujours rembourser toutes les parts au prix affiché.
    function invariant_CoffreSolvable() public view {
        assertLe(vault.convertToAssets(vault.totalSupply()), vault.totalAssets());
    }

    /// @notice Rien ne sort qui ne soit entré : dépôts plus rendement couvrent les retraits et l'encours.
    function invariant_ComptabiliteFermee() public view {
        assertEq(
            handler.totalDeposited() + handler.totalYield(),
            handler.totalWithdrawn() + teur.balanceOf(address(vault))
        );
    }
}
