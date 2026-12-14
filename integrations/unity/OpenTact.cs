// Pure C# P/Invoke wrapper for OpenTact (.tact) v0.8.0 C99 ABI (`include/opentact.h`).
// Strictly blittable structs (`byte` instead of `bool`) for Mono, .NET, and Unity IL2CPP.

using System;
using System.Runtime.InteropServices;

namespace OpenTact
{
    public enum TactStatus : int
    {
        Ok = 0,
        NullPointer = -1,
        InvalidMagic = -2,
        UnsupportedVersion = -3,
        BufferTooSmall = -4,
        UnexpectedEof = -5,
        MissingRequiredChunk = -6,
        DuplicateChunk = -7,
        InvalidChunkLength = -8,
        OutOfRange = -9,
        Uninitialized = -10,
        InvalidTimeline = -11,
        CrcMismatch = -12,
        FramePayloadTooLarge = -13,
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct TactMaterial
    {
        public float roughness;
        public float grain_density;
        public float friction;
        public float stiffness;
        public float damping;
        public float transient_impact;
        public float resonant_freq_hz;
        public byte has_thermal;
        public float temperature_c;
        public float thermal_conductivity;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct TactTouchState
    {
        public float slide_velocity_m_s;
        public float normal_force_n;
        public byte trigger_impact;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct TactBleTouchPacket
    {
        public byte material_id;
        public byte flags;
        public ushort seq;
        public float slide_velocity_m_s;
        public float normal_force_n;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct TactBleDeviceCaps
    {
        public ushort capability_bitmask;
        public ushort sample_rate_hz;
        public byte actuator_type;
        public byte max_material_slots;
        public byte fw_major;
        public byte fw_minor;
    }

    /// <summary>Opaque 8-byte aligned TactSynth storage (`uint64_t _opaque[32]` = 256 bytes).</summary>
    [StructLayout(LayoutKind.Explicit, Size = 256)]
    public struct TactSynth
    {
        [FieldOffset(0)] private ulong _alignHead;
        [FieldOffset(248)] private ulong _alignTail;
    }

    /// <summary>Opaque 8-byte aligned TactTimelinePlayer storage (`uint64_t _opaque[48]` = 384 bytes).</summary>
    [StructLayout(LayoutKind.Explicit, Size = 384)]
    public struct TactTimelinePlayer
    {
        [FieldOffset(0)] private ulong _alignHead;
        [FieldOffset(376)] private ulong _alignTail;
    }

    /// <summary>Opaque 8-byte aligned TactFrameDecoder storage (`uint64_t _opaque[136]` = 1088 bytes).</summary>
    [StructLayout(LayoutKind.Explicit, Size = 1088)]
    public struct TactFrameDecoder
    {
        [FieldOffset(0)] private ulong _alignHead;
        [FieldOffset(1080)] private ulong _alignTail;
    }

    public static class NativeMethods
    {
#if (UNITY_IOS || UNITY_WEBGL) && !UNITY_EDITOR
        private const string LibName = "__Internal";
#else
        private const string LibName = "opentact_ffi";
#endif

        public const int MaxMaterialBytes = 20;
        public const int MechanicalOnlyBytes = 16;
        public const int FrameMaxPayload = 1024;
        public const int FrameMaxWireSize = 1031;
        public const int BleTouchPacketSize = 8;
        public const int BleDeviceCapsSize = 8;

        public const byte BleTouchFlagActive = 0x01;
        public const byte BleTouchFlagTriggerImpact = 0x02;
        public const byte BleTouchFlagSelectLoadSlot = 0x04;

        public const byte ActuatorLra = 0x01;
        public const byte ActuatorVcm = 0x02;
        public const byte ActuatorErm = 0x03;
        public const byte ActuatorPiezo = 0x04;
        public const byte ActuatorUltrasonic = 0x05;
        public const byte ActuatorThermal = 0x06;

        public const string BleServiceUuid = "54414354-0001-4000-8000-4f50454e5441";
        public const string BleCharMaterialLoadUuid = "54414354-0002-4000-8000-4f50454e5441";
        public const string BleCharTouchControlUuid = "54414354-0003-4000-8000-4f50454e5441";
        public const string BleCharDeviceCapsUuid = "54414354-0004-4000-8000-4f50454e5441";

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern byte opentact_version_byte();

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern UIntPtr opentact_encoded_size(ref TactMaterial material);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_encode(
            ref TactMaterial material,
            byte[] out_buf,
            UIntPtr out_cap,
            out UIntPtr out_written
        );

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_decode(
            byte[] data,
            UIntPtr data_len,
            out TactMaterial out_material
        );

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_synth_init(
            ref TactSynth synth,
            ref TactMaterial material,
            uint sample_rate_hz,
            uint seed
        );

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_synth_set_touch(
            ref TactSynth synth,
            ref TactTouchState touch
        );

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_synth_trigger_impact(
            ref TactSynth synth,
            float normal_force_n
        );

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_synth_render(
            ref TactSynth synth,
            float[] out_samples,
            UIntPtr num_samples
        );

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_timeline_init(
            ref TactTimelinePlayer player,
            IntPtr tact_bytes,
            UIntPtr tact_len,
            float sample_rate_hz
        );

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_timeline_render(
            ref TactTimelinePlayer player,
            ref TactSynth synth,
            float[] out_pcm,
            UIntPtr frames
        );

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_timeline_reset(ref TactTimelinePlayer player);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_timeline_is_finished(ref TactTimelinePlayer player);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_frame_encode(
            byte flags,
            byte[] payload,
            UIntPtr payload_len,
            byte[] out_buf,
            UIntPtr out_cap,
            out UIntPtr out_written
        );

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_frame_decoder_init(ref TactFrameDecoder decoder);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_frame_decoder_reset(ref TactFrameDecoder decoder);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_frame_decoder_push_byte(
            ref TactFrameDecoder decoder,
            byte raw_byte,
            out byte out_flags,
            out IntPtr out_payload_ptr,
            out UIntPtr out_payload_len
        );

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_ble_encode_touch(
            ref TactBleTouchPacket pkt,
            byte[] out_buf,
            UIntPtr out_cap,
            out UIntPtr out_written
        );

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_ble_decode_touch(
            byte[] data,
            UIntPtr data_len,
            out TactBleTouchPacket out_pkt
        );

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_ble_encode_device_caps(
            ref TactBleDeviceCaps caps,
            byte[] out_buf,
            UIntPtr out_cap,
            out UIntPtr out_written
        );

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_ble_decode_device_caps(
            byte[] data,
            UIntPtr data_len,
            out TactBleDeviceCaps out_caps
        );

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int opentact_ble_seq_is_newer(ushort new_seq, ushort last_seq);
    }
}
