import bluetooth from './logos/bluetooth.svg';
import gsm from './logos/gsm.svg';
import lorawan from './logos/lorawan.svg';
import wifi from './logos/wifi.svg';
import zigbee from './logos/zigbee.svg';

const logos = { bluetooth, gsm, lorawan, wifi, zigbee };

export type RadioName = keyof typeof logos;

/** The logo of a radio in its own colours, so on white in both themes. Its name must stand beside it. */
export function RadioLogo({ of }: { of: RadioName }) {
  return (
    <span className="au-radio" data-of={of}>
      <img src={logos[of]} alt="" />
    </span>
  );
}
