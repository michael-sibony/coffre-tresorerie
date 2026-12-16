// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {IAccessControl} from "@openzeppelin/contracts/access/IAccessControl.sol";
import {Pausable} from "@openzeppelin/contracts/utils/Pausable.sol";
import {ERC4626} from "@openzeppelin/contracts/token/ERC20/extensions/ERC4626.sol";
import {TimelockController} from "@openzeppelin/contracts/governance/TimelockController.sol";

import {TestEuro} from "../src/TestEuro.sol";
import {TreasuryVault} from "../src/TreasuryVault.sol";

contract TreasuryVaultTest is Test {
    uint256 internal constant DELAY = 2 days;
    uint256 internal constant CAP = 1_000_000e6;

    TestEuro internal teur;
    TimelockController internal timelock;
    TreasuryVault internal vault;

    address internal operator = makeAddr("operateur");
    address internal alice = makeAddr("alice");
    address internal bob = makeAddr("bob");
    address internal mallory = makeAddr("mallory");

    function setUp() public {
        teur = new TestEuro(address(this), 50_000_000e6);
        address[] memory roles = new address[](1);
        roles[0] = operator;
        timelock = new TimelockController(DELAY, roles, roles, address(0));
        vault = new TreasuryVault(IERC20(address(teur)), address(timelock), operator, CAP);

        vm.startPrank(operator);
        vault.setAllowed(alice, true);
        vault.setAllowed(bob, true);
        vault.setAllowed(operator, true);
        vm.stopPrank();

        for (uint256 i; i < 4; ++i) {
            address who = [alice, bob, mallory, operator][i];
            teur.mint(who, 200_000e6);
            vm.prank(who);
            teur.approve(address(vault), type(uint256).max);
        }
    }

    // ------------------------------------------------------------ dépôts et retraits

    function test_DepotPuisRetraitComplet() public {
        vm.prank(alice);
        uint256 shares = vault.deposit(10_000e6, alice);
        assertEq(vault.balanceOf(alice), shares);
        assertEq(vault.totalAssets(), 10_000e6);

        vm.prank(alice);
        uint256 assets = vault.redeem(shares, alice, alice);
        assertEq(assets, 10_000e6);
        assertEq(vault.totalSupply(), 0);
    }

    function test_DepotRefuseHorsListeBlanche() public {
        vm.prank(mallory);
        vm.expectRevert(abi.encodeWithSelector(ERC4626.ERC4626ExceededMaxDeposit.selector, mallory, 1e6, 0));
        vault.deposit(1e6, mallory);
    }

    function test_DepotPourUnTiersExigeQueLePayeurSoitVerifie() public {
        vm.prank(mallory);
        vm.expectRevert(abi.encodeWithSelector(TreasuryVault.NotAllowed.selector, mallory));
        vault.deposit(1e6, alice);
    }

    function test_PlafondDeDepot() public {
        vm.prank(alice);
        vault.deposit(150_000e6, alice);
        vm.prank(bob);
        vault.deposit(150_000e6, bob);
        assertEq(vault.maxDeposit(alice), CAP - 300_000e6);
    }

    function test_PlafondAtteint() public {
        vm.prank(address(timelock));
        vault.setDepositCap(5_000e6);
        vm.prank(alice);
        vault.deposit(5_000e6, alice);
        assertEq(vault.maxDeposit(alice), 0);

        vm.prank(alice);
        vm.expectRevert(abi.encodeWithSelector(ERC4626.ERC4626ExceededMaxDeposit.selector, alice, 1, 0));
        vault.deposit(1, alice);
    }

    function test_RetraitVersUnTiersNonVerifieRefuse() public {
        vm.prank(alice);
        vault.deposit(1_000e6, alice);
        vm.prank(alice);
        vm.expectRevert(abi.encodeWithSelector(TreasuryVault.NotAllowed.selector, mallory));
        vault.withdraw(500e6, mallory, alice);
    }

    function test_EntrepriseRetireeDeLaListePeutSortirChezElle() public {
        vm.prank(alice);
        uint256 shares = vault.deposit(1_000e6, alice);
        vm.prank(operator);
        vault.setAllowed(alice, false);

        vm.prank(alice);
        uint256 assets = vault.redeem(shares, alice, alice);
        assertEq(assets, 1_000e6);
    }

    function test_PartsNeCirculentQuEntreVerifies() public {
        vm.prank(alice);
        uint256 shares = vault.deposit(1_000e6, alice);

        vm.prank(alice);
        vm.expectRevert(abi.encodeWithSelector(TreasuryVault.NotAllowed.selector, mallory));
        vault.transfer(mallory, shares);

        vm.prank(alice);
        assertTrue(vault.transfer(bob, shares));
        assertEq(vault.balanceOf(bob), shares);
    }

    // ------------------------------------------------------------ pause et timelock

    function test_PauseBloqueToutEtSeulLeTimelockRelance() public {
        vm.prank(alice);
        uint256 shares = vault.deposit(1_000e6, alice);

        vm.prank(operator);
        vault.pause();
        assertEq(vault.maxDeposit(alice), 0);
        assertEq(vault.maxRedeem(alice), 0);

        vm.prank(alice);
        vm.expectRevert(abi.encodeWithSelector(ERC4626.ERC4626ExceededMaxRedeem.selector, alice, shares, 0));
        vault.redeem(shares, alice, alice);

        bytes32 adminRole = vault.DEFAULT_ADMIN_ROLE();
        vm.prank(operator);
        vm.expectRevert(
            abi.encodeWithSelector(IAccessControl.AccessControlUnauthorizedAccount.selector, operator, adminRole)
        );
        vault.unpause();

        vm.prank(address(timelock));
        vault.unpause();
        vm.prank(alice);
        vault.redeem(shares, alice, alice);
    }

    function test_TransfertBloqueEnPause() public {
        vm.prank(alice);
        uint256 shares = vault.deposit(1_000e6, alice);
        vm.prank(operator);
        vault.pause();
        vm.prank(alice);
        vm.expectRevert(Pausable.EnforcedPause.selector);
        vault.transfer(bob, shares);
    }

    function test_AppelAdminDirectRefuse() public {
        bytes32 adminRole = vault.DEFAULT_ADMIN_ROLE();
        vm.prank(operator);
        vm.expectRevert(
            abi.encodeWithSelector(IAccessControl.AccessControlUnauthorizedAccount.selector, operator, adminRole)
        );
        vault.setDepositCap(1);
    }

    function test_ChangementDePlafondPasseParLeDelai() public {
        bytes memory data = abi.encodeCall(TreasuryVault.setDepositCap, (2_000_000e6));
        bytes32 salt = keccak256("plafond-2M");

        vm.prank(operator);
        timelock.schedule(address(vault), 0, data, bytes32(0), salt, DELAY);

        vm.prank(operator);
        vm.expectRevert();
        timelock.execute(address(vault), 0, data, bytes32(0), salt);

        vm.warp(block.timestamp + DELAY);
        vm.prank(operator);
        timelock.execute(address(vault), 0, data, bytes32(0), salt);
        assertEq(vault.depositCap(), 2_000_000e6);
    }

    function test_PersonneNePeutProgrammerSaufLeProposant() public {
        bytes memory data = abi.encodeCall(TreasuryVault.setDepositCap, (1));
        vm.prank(mallory);
        vm.expectRevert();
        timelock.schedule(address(vault), 0, data, bytes32(0), bytes32(0), DELAY);
    }

    // ------------------------------------------------------------ rendement

    function test_RendementFaitMonterLePrixDeLaPart() public {
        vm.prank(alice);
        uint256 shares = vault.deposit(100_000e6, alice);
        uint256 avant = vault.convertToAssets(shares);

        vm.prank(operator);
        vault.distributeYield(100e6);

        uint256 apres = vault.convertToAssets(shares);
        assertGt(apres, avant);
        assertApproxEqAbs(apres, 100_100e6, 1);
    }

    function test_RendementPlafonne() public {
        vm.prank(alice);
        vault.deposit(100_000e6, alice);
        vm.prank(operator);
        vm.expectRevert(abi.encodeWithSelector(TreasuryVault.YieldTooHigh.selector, 101e6, 100e6));
        vault.distributeYield(101e6);
    }

    function test_RendementUneFoisParJour() public {
        vm.prank(alice);
        vault.deposit(100_000e6, alice);
        vm.prank(operator);
        vault.distributeYield(50e6);

        uint256 nextAllowed = block.timestamp + vault.YIELD_INTERVAL();
        vm.prank(operator);
        vm.expectRevert(abi.encodeWithSelector(TreasuryVault.YieldTooSoon.selector, nextAllowed));
        vault.distributeYield(50e6);

        vm.warp(block.timestamp + 1 days);
        vm.prank(operator);
        vault.distributeYield(50e6);
    }

    function test_RendementReserveAuRole() public {
        vm.prank(alice);
        vault.deposit(100_000e6, alice);
        bytes32 yieldRole = vault.YIELD_ROLE();
        vm.prank(alice);
        vm.expectRevert(
            abi.encodeWithSelector(IAccessControl.AccessControlUnauthorizedAccount.selector, alice, yieldRole)
        );
        vault.distributeYield(1e6);
    }

    // ------------------------------------------------------------ attaque par inflation

    /// @dev Le premier déposant donne 1 unité puis « offre » 50 000 tEUR au coffre pour gonfler
    ///      le prix de la part. Avec le décalage de décimales, la victime garde presque tout.
    function test_AttaqueParInflationNonRentable() public {
        vm.prank(operator);
        vault.setAllowed(mallory, true);

        vm.startPrank(mallory);
        vault.deposit(1, mallory);
        assertTrue(teur.transfer(address(vault), 50_000e6));
        vm.stopPrank();

        vm.prank(alice);
        uint256 shares = vault.deposit(10_000e6, alice);
        assertGt(shares, 0);
        assertApproxEqRel(vault.convertToAssets(shares), 10_000e6, 0.001e18);

        uint256 malloryShares = vault.balanceOf(mallory);
        vm.prank(mallory);
        uint256 recupere = vault.redeem(malloryShares, mallory, mallory);
        assertLt(recupere, 50_000e6);
    }

    // ------------------------------------------------------------ fuzz

    function testFuzz_AllerRetourSansGain(uint256 amount) public {
        amount = bound(amount, 1, 200_000e6);
        vm.prank(alice);
        uint256 shares = vault.deposit(amount, alice);
        vm.prank(alice);
        uint256 back = vault.redeem(shares, alice, alice);
        assertLe(back, amount);
        assertGe(back + 1, amount);
    }

    function testFuzz_DeuxDeposantsPartagentLeRendement(uint256 a, uint256 b) public {
        a = bound(a, 1_000e6, 100_000e6);
        b = bound(b, 1_000e6, 100_000e6);
        vm.prank(alice);
        uint256 sa = vault.deposit(a, alice);
        vm.prank(bob);
        uint256 sb = vault.deposit(b, bob);

        uint256 yieldAmount = (vault.totalAssets() * vault.MAX_YIELD_BPS()) / 10_000;
        assertGt(yieldAmount, 0);
        vm.prank(operator);
        vault.distributeYield(yieldAmount);

        uint256 va = vault.convertToAssets(sa);
        uint256 vb = vault.convertToAssets(sb);
        assertGe(va, a);
        assertGe(vb, b);
        assertLe(va + vb, a + b + yieldAmount);
    }
}
