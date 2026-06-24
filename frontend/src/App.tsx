import { NavLink, Outlet } from "react-router-dom";

const navItems = [
  { to: "/", label: "Markets", end: true },
  { to: "/portfolio", label: "Portfolio", end: false },
  { to: "/admin", label: "Admin", end: false },
];

export default function App() {
  return (
    <div className="mx-auto flex min-h-screen max-w-5xl flex-col px-4">
      <header className="flex items-center justify-between border-b border-neutral-800 py-4">
        <NavLink to="/" className="text-xl font-semibold tracking-tight">
          Polana
        </NavLink>
        <nav className="flex items-center gap-1">
          {navItems.map((item) => (
            <NavLink
              key={item.to}
              to={item.to}
              end={item.end}
              className={({ isActive }) =>
                `rounded-md px-3 py-1.5 text-sm transition-colors ${
                  isActive
                    ? "bg-neutral-800 text-neutral-100"
                    : "text-neutral-400 hover:text-neutral-100"
                }`
              }
            >
              {item.label}
            </NavLink>
          ))}
          {/* Wallet connect + SIWS login land in Phase 4. */}
          <button
            type="button"
            disabled
            className="ml-2 cursor-not-allowed rounded-md border border-neutral-700 px-3 py-1.5 text-sm text-neutral-500"
          >
            Connect Wallet
          </button>
        </nav>
      </header>

      <main className="flex-1 py-8">
        <Outlet />
      </main>

      <footer className="border-t border-neutral-800 py-4 text-center text-xs text-neutral-600">
        Polana — parimutuel prediction markets on Solana · localnet/devnet only
      </footer>
    </div>
  );
}
