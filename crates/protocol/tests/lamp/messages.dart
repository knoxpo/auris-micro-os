// Made by auris-schema from the schema lamp 1.1. Change that file, not this one.

import '../../dart/auris_protocol.dart';

/// The major and the minor version of the schema.
const lampVersion = [1, 1];

/// The scope of the lease `light`.
const lightLease = 1;

/// A newer device may send a value that is not known here.
class Mode {
  const Mode(this.value);

  static const off = Mode(0);
  static const steady = Mode(1);
  static const blink = Mode(2);

  static const values = [off, steady, blink];

  final int value;

  bool get known => values.contains(this);

  @override
  bool operator ==(Object other) => other is Mode && other.value == value;

  @override
  int get hashCode => value;

  @override
  String toString() => switch (value) {
        0 => 'off',
        1 => 'steady',
        2 => 'blink',
        _ => 'unknown value $value',
      };
}

class SetLight extends Message {
  const SetLight({required this.level, this.fadeMs = 0});

  factory SetLight.read(Reader $from) {
    final level = $from.u8();
    int fadeMs = 0;
    if (!$from.isEmpty) {
      fadeMs = $from.u16();
    }
    final $message = SetLight(level: level, fadeMs: fadeMs);
    $message.check();
    return $message;
  }

  /// In %. At most 100.
  final int level;

  /// In ms. Since version 1.1.
  final int fadeMs;

  static const groupId = 64;
  static const kindId = 1;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => SetLightReply.kindId;

  @override
  bool get mayRepeat => true;

  @override
  bool get isKept => level <= 100;

  @override
  void writeTo(Writer $to) {
    $to.u8(level);
    $to.u16(fadeMs);
  }
}

class SetLightReply extends Message {
  const SetLightReply();

  factory SetLightReply.read(Reader $from) {
    final $message = const SetLightReply();
    $message.check();
    return $message;
  }

  static const groupId = 64;
  static const kindId = 129;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {}
}

class Light extends StateRecord {
  const Light({required this.revision, required this.mode, required this.level});

  factory Light.read(Reader $from) {
    final revision = $from.u32();
    final mode = Mode($from.u8());
    final level = $from.u8();
    final $message = Light(revision: revision, mode: mode, level: level);
    $message.check();
    return $message;
  }

  @override
  final int revision;

  final Mode mode;

  /// In %.
  final int level;

  static const groupId = 65;
  static const kindId = 129;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {
    $to.u32(revision);
    $to.u8(mode.value);
    $to.u8(level);
  }
}

class Supply extends Message {
  const Supply({required this.count, required this.atMs, required this.voltage, required this.temperature});

  factory Supply.read(Reader $from) {
    final count = $from.u16();
    final atMs = $from.u32();
    final voltage = $from.u16();
    final temperature = $from.i16();
    final $message = Supply(count: count, atMs: atMs, voltage: voltage, temperature: temperature);
    $message.check();
    return $message;
  }

  final int count;

  final int atMs;

  /// In mV.
  final int voltage;

  /// In 0.1 C.
  final int temperature;

  static const groupId = 66;
  static const kindId = 129;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {
    $to.u16(count);
    $to.u32(atMs);
    $to.u16(voltage);
    $to.i16(temperature);
  }
}

/// One function for each request. It ends with the reply, or throws [RequestRefused] or [NoAnswer].
class LampCommands {
  const LampCommands(this._client);

  final Client _client;

  /// Needs the role `user`, and the lease `light`. Doing it twice is the same as once.
  Future<SetLightReply> setLight({required int level, int fadeMs = 0}) async =>
      SetLightReply.read(await _client.request(SetLight(level: level, fadeMs: fadeMs)));
}

/// A message of the device, or null if it is from a newer version and not known here.
Message? readLampMessage(Header header, Reader fields) =>
    switch ((header.group, header.kind)) {
      (SetLightReply.groupId, SetLightReply.kindId) => SetLightReply.read(fields),
      (Light.groupId, Light.kindId) => Light.read(fields),
      (Supply.groupId, Supply.kindId) => Supply.read(fields),
      _ => null,
    };
