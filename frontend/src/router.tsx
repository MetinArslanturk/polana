import { createBrowserRouter } from "react-router-dom";
import App from "./App";
import MarketList from "./pages/MarketList";
import MarketDetail from "./pages/MarketDetail";
import Portfolio from "./pages/Portfolio";
import Admin from "./pages/Admin";

// Routes mirror CLAUDE.md §7: market list, detail+bet, portfolio, admin (gated later).
export const router = createBrowserRouter([
  {
    path: "/",
    element: <App />,
    children: [
      { index: true, element: <MarketList /> },
      { path: "markets/:id", element: <MarketDetail /> },
      { path: "portfolio", element: <Portfolio /> },
      { path: "admin", element: <Admin /> },
    ],
  },
]);
