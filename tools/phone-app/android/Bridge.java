// Passes frames between `auris-phone` on a Mac and one device with Auris Connect, over the Bluetooth of this phone. It
// knows nothing of what is in the frames. For tests only. tools/phone/src/lines.rs says what each line means, and
// tools/phone/bridge/Bridge.swift does the same on a Mac or an iPhone.
package dev.auris.test.phone;

import android.annotation.SuppressLint;
import android.app.*;
import android.bluetooth.*;
import android.bluetooth.le.*;
import android.content.*;
import android.net.LocalServerSocket;
import android.net.LocalSocket;
import android.os.*;
import android.view.WindowManager;
import android.widget.TextView;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.*;

/**
 * Everything runs in the main thread, except reading from the Mac. The newer forms of some calls only exist since Android
 * 13, and the older ones work everywhere.
 */
@SuppressLint("MissingPermission")
@SuppressWarnings("deprecation")
public final class Bridge extends Activity {
  static final UUID SERVICE = UUID.fromString("69F30001-29FD-4372-AD4F-3ABA0053171F");
  static final UUID REQUEST = UUID.fromString("69F30002-29FD-4372-AD4F-3ABA0053171F");
  static final UUID REPLY = UUID.fromString("69F30003-29FD-4372-AD4F-3ABA0053171F");
  static final UUID SUBSCRIBE = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb");
  static final int LONGEST_FRAME = 512, LONGEST_LINE = 1100;

  enum State { IDLE, LOOKING, JOINING, CONNECTED, LEAVING }

  final Handler main = new Handler(Looper.getMainLooper());
  State state = State.IDLE;
  OutputStream mac;
  BluetoothLeScanner scanner;
  BluetoothGatt gatt;
  BluetoothGattCharacteristic request;
  boolean writes;
  /** Bluetooth was turned off, and an order to connect has come since. */
  boolean off, waits;
  /** How often it may still try to connect after status 133. */
  int again;
  /** The device whose keys the phone is removing. */
  BluetoothDevice forgets;
  int room;
  TextView text;

  /** Android may stop an app in the background. With this and its notification, it does not. */
  public static final class Keep extends Service {
    @Override public int onStartCommand(Intent intent, int flags, int id) {
      NotificationChannel channel = new NotificationChannel("keep", "Test runs", NotificationManager.IMPORTANCE_LOW);
      getSystemService(NotificationManager.class).createNotificationChannel(channel);
      startForeground(1, new Notification.Builder(this, "keep").setContentTitle("Auris phone test")
          .setSmallIcon(android.R.drawable.stat_sys_data_bluetooth).build());
      return START_NOT_STICKY;
    }

    @Override public IBinder onBind(Intent intent) { return null; }
  }

  // scripts/two_phones.py reads these two.
  @Override protected void onStart() {
    super.onStart();
    say("note app: it is in front");
  }

  @Override protected void onStop() {
    super.onStop();
    say("note app: it is in the background");
  }

  @Override protected void onDestroy() {
    super.onDestroy();
    stopService(new Intent(this, Keep.class));
  }

  @Override protected void onCreate(Bundle saved) {
    super.onCreate(saved);
    getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    text = new TextView(this);
    text.setPadding(40, 160, 40, 40);
    setContentView(text);
    show("waiting for the Mac");
    registerReceiver(power, new IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED));
    registerReceiver(bonds, new IntentFilter(BluetoothDevice.ACTION_BOND_STATE_CHANGED));
    startForegroundService(new Intent(this, Keep.class));
    new Thread(this::listen).start();
  }

  void show(String what) { text.setText("Auris phone test\nFor a test board only.\n\n" + what); }

  // The Mac

  void listen() {
    try (LocalServerSocket server = new LocalServerSocket("auris-phone-test")) {
      while (true) {
        try (LocalSocket socket = server.accept()) {
          // Only adb, and no other app on this phone.
          int who = socket.getPeerCredentials().getUid();
          if (who != android.os.Process.SHELL_UID && who != android.os.Process.ROOT_UID) continue;
          OutputStream out = socket.getOutputStream();
          main.post(() -> begin(out));
          read(socket.getInputStream());
          main.post(this::leave);
        } catch (IOException gone) {
          main.post(this::leave);
        }
      }
    } catch (IOException error) {
      main.post(() -> show("This app runs already, or cannot listen: " + error.getMessage()));
    }
  }

  void read(InputStream in) throws IOException {
    ByteArrayOutputStream line = new ByteArrayOutputStream();
    for (int next; (next = in.read()) >= 0; ) {
      if (next != '\n') {
        line.write(next);
        if (line.size() > LONGEST_LINE) throw new IOException("a line is too long");
        continue;
      }
      String order = new String(line.toByteArray(), StandardCharsets.US_ASCII);
      line.reset();
      main.post(() -> obey(order));
    }
  }

  void begin(OutputStream out) {
    leave();
    mac = out;
    BluetoothAdapter adapter = getSystemService(BluetoothManager.class).getAdapter();
    if (adapter == null || !adapter.isEnabled()) {
      say("failed Bluetooth is off here");
      return;
    }
    off = waits = false;
    scanner = adapter.getBluetoothLeScanner();
    say("ready");
  }

  void say(String line) {
    if (mac == null) return;
    try {
      mac.write((line.replaceAll("[^ -~]", "?") + "\n").getBytes(StandardCharsets.US_ASCII));
      mac.flush();
    } catch (IOException gone) {
      mac = null;
    }
    if (!line.startsWith("reply") && !line.equals("written")) show(line);
  }

  void obey(String line) {
    if (line.equals("connect") && off) {
      waits = true;
      return;
    }
    if (line.equals("connect") && state == State.IDLE) {
      BluetoothDevice last = last();
      if (last != null && last.getBondState() == BluetoothDevice.BOND_BONDED) {
        // Without a search: Android allows an app only 5 of them in 30 seconds, and then finds nothing and does not say why.
        join(last);
        return;
      }
      state = State.LOOKING;
      ScanFilter filter = new ScanFilter.Builder().setServiceUuid(new ParcelUuid(SERVICE)).build();
      ScanSettings fast = new ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY).build();
      scanner.startScan(List.of(filter), fast, found);
      limit(20, "no device with Auris Connect is near");
    } else if (line.startsWith("write ") && state == State.CONNECTED && !writes) {
      byte[] frame = bytes(line.substring(6));
      writes = true;
      request.setWriteType(BluetoothGattCharacteristic.WRITE_TYPE_DEFAULT);
      if (frame == null || !request.setValue(frame) || !gatt.writeCharacteristic(request)) {
        writes = false;
        say("failed the phone does not write");
      }
    } else if (line.equals("forget") && state == State.IDLE) {
      forget();
    } else if (line.equals("disconnect") && state == State.CONNECTED) {
      state = State.LEAVING;
      gatt.disconnect();
      limit(10, "the system does not end the connection");
    } else if ((line.equals("disconnect") || line.startsWith("write ")) && state == State.IDLE) {
      // The connection may have ended while this was on its way.
      say("disconnected");
    } else {
      say("failed an order came at the wrong time");
    }
  }

  /** The bytes of `3 800a00`, or null. */
  static byte[] bytes(String text) {
    String[] parts = text.split(" ", -1);
    if (parts.length != 2 || !parts[1].matches("([0-9a-f]{2})+")) return null;
    byte[] bytes = new byte[parts[1].length() / 2];
    for (int i = 0; i < bytes.length; i++) bytes[i] = (byte) Integer.parseInt(parts[1].substring(2 * i, 2 * i + 2), 16);
    return bytes.length <= LONGEST_FRAME && parts[0].equals("" + bytes.length) ? bytes : null;
  }

  // The device

  void limit(int seconds, String why) {
    main.removeCallbacksAndMessages(this);
    main.postAtTime(() -> giveUp(why), this, SystemClock.uptimeMillis() + seconds * 1000L);
  }

  /** The order did not work, but another one may. */
  void giveUp(String why) {
    leave();
    say("failed " + why);
  }

  void leave() {
    main.removeCallbacksAndMessages(this);
    if (state == State.LOOKING && !off) scanner.stopScan(found);
    if (gatt != null) {
      gatt.disconnect();
      gatt.close();
    }
    gatt = null;
    request = null;
    writes = false;
    state = State.IDLE;
  }

  /** The last device that this app was connected to, or null. */
  BluetoothDevice last() {
    String last = getPreferences(MODE_PRIVATE).getString("last", null);
    return last == null ? null : getSystemService(BluetoothManager.class).getAdapter().getRemoteDevice(last);
  }

  void join(BluetoothDevice which) {
    state = State.JOINING;
    again = 3;
    // The device itself waits 30 seconds for the encryption.
    limit(45, "the device did not let this side in");
    open(which);
  }

  void open(BluetoothDevice which) {
    gatt = which.connectGatt(this, false, device, BluetoothDevice.TRANSPORT_LE, BluetoothDevice.PHY_LE_1M_MASK, main);
  }

  final ScanCallback found = new ScanCallback() {
    @Override public void onScanResult(int type, ScanResult result) {
      if (state != State.LOOKING) return;
      scanner.stopScan(this);
      getPreferences(MODE_PRIVATE).edit().putString("last", result.getDevice().getAddress()).apply();
      join(result.getDevice());
    }

    @Override public void onScanFailed(int error) { giveUp("the phone cannot look for devices, " + error); }
  };

  final BluetoothGattCallback device = new BluetoothGattCallback() {
    @Override public void onConnectionStateChange(BluetoothGatt of, int status, int now) {
      if (of != gatt) return;
      if (now == BluetoothProfile.STATE_CONNECTED) {
        if (!of.requestMtu(247)) giveUp("the phone does not ask for longer packets");
      } else if (now == BluetoothProfile.STATE_DISCONNECTED) {
        if (state == State.JOINING && status == 133 && request == null && again > 0) {
          // Android says this for many faults, and an app is expected to try again.
          again--;
          say("note the phone did not connect, status 133, and tries again");
          of.close();
          main.postAtTime(() -> open(of.getDevice()), this, SystemClock.uptimeMillis() + 500);
          return;
        }
        if (state == State.JOINING) {
          giveUp("the connection ended, status " + status);
          return;
        }
        if (state == State.CONNECTED) say("note the connection ended, status " + status);
        leave();
        say("disconnected");
      }
    }

    @Override public void onMtuChanged(BluetoothGatt of, int mtu, int status) {
      // The device may ask for another one later.
      if (of != gatt || state != State.JOINING || request != null) return;
      room = Math.min(LONGEST_FRAME, mtu - 3);
      if (!of.discoverServices()) giveUp("the phone does not ask for the services");
    }

    @Override public void onServicesDiscovered(BluetoothGatt of, int status) {
      if (of != gatt || state != State.JOINING) return;
      BluetoothGattService auris = of.getService(SERVICE);
      request = auris == null ? null : auris.getCharacteristic(REQUEST);
      if (request == null || auris.getCharacteristic(REPLY) == null) {
        giveUp("the device has other values than expected, status " + status);
        return;
      }
      if (of.getDevice().getBondState() == BluetoothDevice.BOND_BONDED) {
        subscribe();
      } else {
        say("note if the system shows a window about pairing, please answer it within 30 seconds");
        if (!of.getDevice().createBond()) giveUp("the phone does not pair");
      }
    }

    @Override public void onDescriptorWrite(BluetoothGatt of, BluetoothGattDescriptor value, int status) {
      if (of != gatt || state != State.JOINING) return;
      if (status != BluetoothGatt.GATT_SUCCESS) {
        giveUp("the device does not send its replies, status " + status);
        return;
      }
      main.removeCallbacksAndMessages(Bridge.this);
      state = State.CONNECTED;
      say("connected " + room);
    }

    @Override public void onCharacteristicChanged(BluetoothGatt of, BluetoothGattCharacteristic from) {
      byte[] frame = from.getValue();
      if (of != gatt || state != State.CONNECTED || !from.getUuid().equals(REPLY)) return;
      if (frame.length == 0 || frame.length > LONGEST_FRAME) say("failed a reply has a wrong length");
      else {
        StringBuilder hex = new StringBuilder();
        for (byte one : frame) hex.append(String.format("%02x", one));
        say("reply " + frame.length + " " + hex);
      }
    }

    @Override public void onCharacteristicWrite(BluetoothGatt of, BluetoothGattCharacteristic to, int status) {
      if (of != gatt || state != State.CONNECTED || !writes) return;
      writes = false;
      say(status == BluetoothGatt.GATT_SUCCESS ? "written" : "failed the write was refused, status " + status);
    }
  };

  /** The device gives its replies only to an encrypted connection. */
  void subscribe() {
    BluetoothGattCharacteristic reply = gatt.getService(SERVICE).getCharacteristic(REPLY);
    BluetoothGattDescriptor value = reply.getDescriptor(SUBSCRIBE);
    boolean asks = (reply.getProperties() & BluetoothGattCharacteristic.PROPERTY_NOTIFY) == 0;
    byte[] on = asks ? BluetoothGattDescriptor.ENABLE_INDICATION_VALUE : BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE;
    if (value == null || !gatt.setCharacteristicNotification(reply, true)
        || !value.setValue(on) || !gatt.writeDescriptor(value)) giveUp("the phone does not ask for the replies");
  }

  /** Flight mode. Android may say nothing more about the connection then. */
  final BroadcastReceiver power = new BroadcastReceiver() {
    @Override public void onReceive(Context context, Intent intent) {
      int now = intent.getIntExtra(BluetoothAdapter.EXTRA_STATE, 0);
      if (now == BluetoothAdapter.STATE_ON && off) {
        off = false;
        scanner = getSystemService(BluetoothManager.class).getAdapter().getBluetoothLeScanner();
        say("note Bluetooth is on again");
        if (waits) {
          waits = false;
          obey("connect");
        }
      } else if (now != BluetoothAdapter.STATE_ON && !off) {
        State was = state;
        off = true;
        leave();
        if (was == State.CONNECTED || was == State.LEAVING) say("disconnected");
        else if (was != State.IDLE) say("failed Bluetooth is off here");
      }
    }
  };

  final BroadcastReceiver bonds = new BroadcastReceiver() {
    @Override public void onReceive(Context context, Intent intent) {
      BluetoothDevice which = intent.getParcelableExtra(BluetoothDevice.EXTRA_DEVICE);
      int now = intent.getIntExtra(BluetoothDevice.EXTRA_BOND_STATE, 0);
      if (now == BluetoothDevice.BOND_NONE && which != null && which.equals(forgets)) {
        forgets = null;
        say("done");
        return;
      }
      if (state != State.JOINING || gatt == null || request == null || !gatt.getDevice().equals(which)) return;
      if (now == BluetoothDevice.BOND_BONDED) subscribe();
      else if (now == BluetoothDevice.BOND_NONE) giveUp("the phone and the device did not pair");
    }
  };

  /**
   * Removes the Bluetooth keys of the last device of this app, and of no other one. The board has lost its own by then,
   * and Android would hold on to them. Android has no public way for it, so this is only right for a test.
   */
  void forget() {
    BluetoothDevice which = last();
    if (which == null || which.getBondState() == BluetoothDevice.BOND_NONE) {
      say("done");
      return;
    }
    try {
      forgets = which;
      if (Boolean.TRUE.equals(BluetoothDevice.class.getMethod("removeBond").invoke(which))) return;
    } catch (ReflectiveOperationException refused) {
      // Said below.
    }
    forgets = null;
    say("failed the phone does not let the app remove the Bluetooth keys");
  }
}
