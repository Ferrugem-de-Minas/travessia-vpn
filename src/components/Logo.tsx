import logo from "../assets/logo.svg";

/** O mesmo desenho do ícone do app: a ponte de pedra com o sol nascendo no vão do arco. */
export function Logo({ size = 34 }: { size?: number }) {
  return <img src={logo} width={size} height={size} className="logo" alt="" aria-hidden="true" draggable={false} />;
}
