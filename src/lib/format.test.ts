import { describe, expect, it } from "vitest";
import { formatBytes, formatDuration, splitGateway } from "./format";

describe("formatação", () => {
  it("bytes", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1536)).toBe("1,5 KB");
    expect(formatBytes(48 * 1024 * 1024)).toBe("48 MB");
  });

  it("duração", () => {
    expect(formatDuration(9)).toBe("9s");
    expect(formatDuration(65)).toBe("1min 05s");
    expect(formatDuration(3725)).toBe("1h 02min");
  });

  it("separa gateway colado com https e porta", () => {
    expect(splitGateway("https://VPN.Empresa.com.br:10443/remote/login")).toEqual({ host: "vpn.empresa.com.br", port: 10443 });
    expect(splitGateway(" vpn.ex.com ")).toEqual({ host: "vpn.ex.com", port: null });
  });
});
