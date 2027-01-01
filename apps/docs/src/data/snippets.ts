import data from './cli-data.json';
import { program } from '@/lib/emulator';
import { boardFile, lampProgram } from './scene-files';

/** The budgets of a new project, as the real command reported them. */
export const budgets = [
  ...data.report.split('\n\n')[0].matchAll(/^ {2}(\S.*?) +(\d+) +(\d+) +\d+$/gm),
].map(([, name, bytes, limit]) => ({ name, bytes: Number(bytes), limit: Number(limit) }));

/**
 * Code on the product pages. `scripts/generate.ts` colours it with the pages, so that the site
 * does not have to load a highlighter.
 */
export const snippets = {
  program: { language: 'rust', code: program },
  semaphore: {
    language: 'rust',
    code: `static READY: Semaphore = Semaphore::new(0);

fn sensor(cx: ThreadCx) -> ! {
    loop {
        cx.sleep(Duration::from_millis(100));
        READY.release(&cx);
    }
}

fn screen(cx: ThreadCx) -> ! {
    loop {
        let _ = READY.acquire(&cx, Deadline::NEVER);
        println!("a new value");
    }
}`,
  },
  mutex: {
    language: 'rust',
    code: `static LEVEL: Mutex<u32> = Mutex::new(0);

fn refill(cx: &ThreadCx) -> Result<(), TimedOut> {
    let mut level = LEVEL.lock(cx, Deadline::NEVER)?;
    *level += 1;
    Ok(())
} // unlocked here`,
  },
  queue: {
    language: 'rust',
    code: `static SAMPLES: Queue<u16, 8> = Queue::new();

fn store(cx: &ThreadCx, sample: u16) {
    if let Err(Full(lost)) = SAMPLES.send(cx, sample, Deadline::NOW) {
        println!("no room for {lost}");
    }
}

fn next(cx: &ThreadCx) -> Result<u16, TimedOut> {
    SAMPLES.receive(cx, Deadline::NEVER)
}`,
  },
  flags: {
    language: 'rust',
    code: `const WATER: u32 = 1 << 0;
const POWER: u32 = 1 << 1;
static STATE: EventFlags = EventFlags::new();

fn water_is_there(cx: &ThreadCx) {
    STATE.set(cx, WATER);
}

fn ready(cx: &ThreadCx) -> Result<u32, TimedOut> {
    STATE.wait(cx, Wait::All(WATER | POWER), Deadline::NEVER)
}`,
  },
  notification: {
    language: 'rust',
    code: `const STOP: u32 = 1 << 0;

fn stop(cx: &ThreadCx, pump: ThreadId) {
    pump.notify(cx, STOP);
}

fn pump(cx: ThreadCx) -> ! {
    loop {
        if let Ok(bits) = cx.wait_notification(Deadline::NEVER) {
            println!("got {bits:#b}");
        }
    }
}`,
  },
  handlerRefused: {
    language: 'rust',
    code: `fn handler(cx: &IsrCx) {
    READY.acquire(cx, Deadline::NEVER);
    // expected \`&ThreadCx\`, found \`&IsrCx\`
}`,
  },
  handler: {
    language: 'rust',
    code: `fn handler(cx: &IsrCx) {
    READY.release_from_isr(cx);
    // wakes the thread, and never waits
}`,
  },
  buttonWiring: {
    language: 'toml',
    code: `[devices.bell]
driver = "auris-gpio-button"
bind = { input = 32 }
active_low = true
pull = "up"`,
  },
  buttonUse: {
    language: 'rust',
    code: `if let Ok(event) = board.bell.next(&cx, Deadline::NEVER) {
    println!("the bell: {event:?}");
}`,
  },
  lightWiring: {
    language: 'toml',
    code: `[devices.light]
driver = "auris-gpio-led"
bind = { output = 23 }`,
  },
  lightUse: {
    language: 'rust',
    code: `board.light.set(true);`,
  },
  distanceWiring: {
    language: 'toml',
    code: `[devices.distance]
driver = "auris-vl53l0x"
bind = { bus = "i2c0" }
address = 0x29`,
  },
  distanceUse: {
    language: 'rust',
    code: `match board.distance.measure(&cx) {
    Ok(reading) => println!("{} mm", reading.value.millimeters),
    Err(error) => println!("no distance: {error:?}"),
}`,
  },
  voltageWiring: {
    language: 'toml',
    code: `[devices.battery]
driver = "auris-adc-voltage"
bind = { input = 34 }
upper_ohms = 100000
lower_ohms = 100000`,
  },
  voltageUse: {
    language: 'rust',
    code: `match board.battery.measure(&cx) {
    Ok(reading) => println!("{} mV", reading.value.millivolts),
    Err(error) => println!("no voltage: {error:?}"),
}`,
  },
  led: {
    language: 'rust',
    code: `impl<P: OutputPin> Led<P> {
    pub fn set(&mut self, on: bool) -> Result<(), P::Error> {
        self.accepted = false;
        self.output.set_state((on != self.active_low).into())?;
        self.on = on;
        self.accepted = true;
        Ok(())
    }
}`,
  },
  dependency: {
    language: 'toml',
    code: `[dependencies]
auris = { package = "auris-os", path = "../auris-micro-os/crates/auris", features = ["esp32"] }
heapless = "0.9"`,
  },
  boardFile: { language: 'toml', code: boardFile },
  lampProgram: { language: 'rust', code: lampProgram },
  report: {
    language: 'json',
    code: JSON.stringify(
      {
        report: {
          budgets: [
            { name: 'program', bytes: budgets[0].bytes, limit_bytes: budgets[0].limit, ok: true },
          ],
        },
      },
      null,
      2,
    ),
  },
};

export type SnippetName = keyof typeof snippets;
