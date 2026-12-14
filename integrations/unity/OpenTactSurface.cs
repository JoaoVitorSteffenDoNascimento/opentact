// Reference Unity MonoBehaviour synthesizing real-time OpenTact tactile audio on 3D collisions.
// Uses lightweight synchronization between Unity's physics thread and audio thread (`OnAudioFilterRead`).

using System;
using UnityEngine;

namespace OpenTact
{
    [RequireComponent(typeof(AudioSource))]
    public class OpenTactSurface : MonoBehaviour
    {
        [Tooltip("Compiled .tact binary asset (named with .bytes extension for Unity TextAsset import).")]
        public TextAsset tactAsset;

        [Range(0f, 2f)]
        public float outputGain = 0.85f;

        private TactSynth _synth;
        private bool _initialized;

        private readonly object _touchLock = new object();
        private float _pendingVelocityMs;
        private float _pendingNormalForceN;
        private byte _pendingImpact;
        private float[] _monoScratch = new float[2048];

        private void Awake()
        {
            TactMaterial mat = new TactMaterial
            {
                roughness = 0.65f,
                grain_density = 0.55f,
                friction = 0.50f,
                stiffness = 0.80f,
                damping = 0.35f,
                transient_impact = 0.75f,
                resonant_freq_hz = 210.0f,
                has_thermal = 0,
                temperature_c = 22.0f,
                thermal_conductivity = 0.0f,
            };

            if (tactAsset != null && tactAsset.bytes != null && tactAsset.bytes.Length > 0)
            {
                TactMaterial decoded;
                int status = NativeMethods.opentact_decode(
                    tactAsset.bytes,
                    (UIntPtr)tactAsset.bytes.Length,
                    out decoded
                );
                if (status == (int)TactStatus.Ok)
                {
                    mat = decoded;
                }
            }

            uint sampleRate = (uint)Mathf.Max(1000, AudioSettings.outputSampleRate);
            int initStatus = NativeMethods.opentact_synth_init(ref _synth, ref mat, sampleRate, 0u);
            _initialized = initStatus == (int)TactStatus.Ok;
        }

        private void OnCollisionEnter(Collision collision)
        {
            float impulseMag = collision.impulse.magnitude;
            float speed = collision.relativeVelocity.magnitude;
            lock (_touchLock)
            {
                _pendingVelocityMs = Mathf.Clamp(speed, 0f, 5f);
                _pendingNormalForceN = Mathf.Clamp(0.8f + impulseMag * 0.25f, 0.2f, 20f);
                _pendingImpact = 1;
            }
        }

        private void OnCollisionStay(Collision collision)
        {
            float speed = collision.relativeVelocity.magnitude;
            lock (_touchLock)
            {
                _pendingVelocityMs = Mathf.Clamp(speed, 0f, 5f);
                _pendingNormalForceN = Mathf.Max(_pendingNormalForceN, 1.0f);
            }
        }

        private void OnCollisionExit(Collision _)
        {
            lock (_touchLock)
            {
                _pendingVelocityMs = 0f;
                _pendingNormalForceN = 0f;
                _pendingImpact = 0;
            }
        }

        private void OnAudioFilterRead(float[] data, int channels)
        {
            if (!_initialized || channels <= 0 || data == null || data.Length == 0)
            {
                return;
            }

            int frames = data.Length / channels;
            if (_monoScratch.Length < frames)
            {
                _monoScratch = new float[frames];
            }

            TactTouchState touch;
            lock (_touchLock)
            {
                touch = new TactTouchState
                {
                    slide_velocity_m_s = _pendingVelocityMs,
                    normal_force_n = _pendingNormalForceN,
                    trigger_impact = _pendingImpact,
                };
                _pendingImpact = 0;
            }

            NativeMethods.opentact_synth_set_touch(ref _synth, ref touch);
            NativeMethods.opentact_synth_render(ref _synth, _monoScratch, (UIntPtr)frames);

            for (int f = 0; f < frames; f++)
            {
                float sample = _monoScratch[f] * outputGain;
                int baseIdx = f * channels;
                for (int c = 0; c < channels; c++)
                {
                    data[baseIdx + c] = sample;
                }
            }
        }
    }
}
