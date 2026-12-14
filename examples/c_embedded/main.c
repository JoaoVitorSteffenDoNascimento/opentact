/**
 * @file main.c
 * @brief Bare-metal C99 reference firmware demonstrating OpenTact zero-malloc UART framing,
 *        Timeline synthesis, and real-time single-material touch synthesis.
 */

#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#include "opentact.h"
#include "desk_interaction_asset.h"

/* Compact 4-byte control payload carried inside TACT_MSG_TOUCH_STATE frames:
 *   [velocity_q: u8 (0..2.0 m/s), force_q: u8 (0..10.0 N), trigger_impact: u8, reserved: u8]
 */
typedef struct TouchControlPacket {
    float velocity_m_s;
    float normal_force_n;
    uint8_t trigger_impact;
} TouchControlPacket;

static int decode_touch_control(const uint8_t *payload, size_t len, TouchControlPacket *out) {
    if (payload == NULL || out == NULL || len < 3u) {
        return -1;
    }
    out->velocity_m_s = ((float)payload[0] / 255.0f) * 2.0f;
    out->normal_force_n = ((float)payload[1] / 255.0f) * 10.0f;
    out->trigger_impact = payload[2];
    return 0;
}

int main(void) {
    /* All runtime storage lives in static/stack memory: zero malloc/free calls. */
    static uint8_t uart_tx_wire[TACT_FRAME_MAX_WIRE_SIZE];
    static uint8_t rx_asset_buf[TACT_FRAME_MAX_PAYLOAD];
    static TactFrameDecoder rx_decoder;
    static TactSynth synth;
    static TactTimelinePlayer timeline_player;
    static float pcm_block[256];

    size_t wire_len = 0;
    size_t rx_asset_len = 0;
    uint8_t rx_flags = 0;
    const uint8_t *rx_ptr = NULL;
    size_t rx_len = 0;
    int32_t rc = 0;

    printf("OpenTact C99 Bare-Metal Reference Firmware\n");
    printf("Embedded asset: %u bytes, %u materials, %lu ms\n",
           OPENTACT_DESK_INTERACTION_SIZE,
           OPENTACT_DESK_INTERACTION_MATERIAL_COUNT,
           OPENTACT_DESK_INTERACTION_DURATION_MS);

    /* 1. Initialize UART/SPI/BLE wire frame decoder */
    if (opentact_frame_decoder_init(&rx_decoder) != TACT_OK) {
        fprintf(stderr, "failed to initialize frame decoder\n");
        return 1;
    }

    /* 2. Encode the flash-resident Timeline asset into a CRC-16 wire frame */
    rc = opentact_frame_encode(
        TACT_MSG_TACT_ASSET,
        OPENTACT_DESK_INTERACTION_DATA,
        OPENTACT_DESK_INTERACTION_SIZE,
        uart_tx_wire,
        sizeof(uart_tx_wire),
        &wire_len
    );
    if (rc != TACT_OK) {
        fprintf(stderr, "frame encode failed: %d\n", (int)rc);
        return 1;
    }

    /* 3. Simulate noisy UART RX line before SYNC + byte-by-byte ISR reception */
    const uint8_t line_noise[] = { 0x00u, 0xFFu, 0xAAu, 0x17u, 0xAAu };
    for (size_t i = 0; i < sizeof(line_noise); ++i) {
        if (opentact_frame_decoder_push_byte(&rx_decoder, line_noise[i], &rx_flags, &rx_ptr, &rx_len) != 0) {
            fprintf(stderr, "unexpected frame during noise preamble\n");
            return 1;
        }
    }

    int32_t frame_ready = 0;
    for (size_t i = 0; i < wire_len; ++i) {
        frame_ready = opentact_frame_decoder_push_byte(
            &rx_decoder,
            uart_tx_wire[i],
            &rx_flags,
            &rx_ptr,
            &rx_len
        );
        if (frame_ready < 0) {
            fprintf(stderr, "unexpected frame decode error: %d\n", (int)frame_ready);
            return 1;
        }
    }
    if (frame_ready != 1 || rx_flags != TACT_MSG_TACT_ASSET || rx_len != OPENTACT_DESK_INTERACTION_SIZE) {
        fprintf(stderr, "did not receive expected asset frame (ready=%d, flags=0x%02X, len=%zu)\n",
                (int)frame_ready, rx_flags, rx_len);
        return 1;
    }

    /* Copy out of decoder's internal buffer before the next push_byte() call */
    memcpy(rx_asset_buf, rx_ptr, rx_len);
    rx_asset_len = rx_len;

    /* 4. Verify CRC-16 bit-flip rejection */
    uart_tx_wire[8] ^= 0x20u;
    int32_t crc_status = 0;
    for (size_t i = 0; i < wire_len; ++i) {
        crc_status = opentact_frame_decoder_push_byte(
            &rx_decoder,
            uart_tx_wire[i],
            &rx_flags,
            &rx_ptr,
            &rx_len
        );
        if (crc_status != 0) {
            break;
        }
    }
    if (crc_status != TACT_ERR_CRC_MISMATCH) {
        fprintf(stderr, "expected TACT_ERR_CRC_MISMATCH (-12), got %d\n", (int)crc_status);
        return 1;
    }

    /* 5. Receive a TACT_MSG_TOUCH_STATE control frame over UART */
    const uint8_t ctrl_payload[4] = { 32u, 45u, 1u, 0u }; /* ~0.25 m/s, ~1.76 N, impact=1 */
    rc = opentact_frame_encode(
        TACT_MSG_TOUCH_STATE,
        ctrl_payload,
        sizeof(ctrl_payload),
        uart_tx_wire,
        sizeof(uart_tx_wire),
        &wire_len
    );
    if (rc != TACT_OK) {
        fprintf(stderr, "control frame encode failed: %d\n", (int)rc);
        return 1;
    }
    frame_ready = 0;
    for (size_t i = 0; i < wire_len; ++i) {
        frame_ready = opentact_frame_decoder_push_byte(
            &rx_decoder,
            uart_tx_wire[i],
            &rx_flags,
            &rx_ptr,
            &rx_len
        );
    }
    TouchControlPacket touch_pkt;
    if (frame_ready != 1 || rx_flags != TACT_MSG_TOUCH_STATE ||
        decode_touch_control(rx_ptr, rx_len, &touch_pkt) != 0) {
        fprintf(stderr, "failed to decode TACT_MSG_TOUCH_STATE\n");
        return 1;
    }

    /* 6. Initialize TactSynth + TactTimelinePlayer (zero-copy over rx_asset_buf) */
    TactMaterial default_mat = {
        0.34f, 0.48f, 0.45f, 0.76f, 0.42f, 0.38f, 165.0f, 1u, 23.0f, 0.22f
    };
    const float sample_rate_hz = 8000.0f;
    if (opentact_synth_init(&synth, &default_mat, (uint32_t)sample_rate_hz, 0u) != TACT_OK) {
        fprintf(stderr, "opentact_synth_init failed\n");
        return 1;
    }
    if (opentact_timeline_init(&timeline_player, rx_asset_buf, rx_asset_len, sample_rate_hz) != TACT_OK) {
        fprintf(stderr, "opentact_timeline_init failed\n");
        return 1;
    }

    double sum_sq = 0.0;
    float peak = 0.0f;
    size_t total_frames = 0;

    /* Render in 256-frame blocks until Timeline completion (safety cap at 40,000 frames = 5s) */
    while (opentact_timeline_is_finished(&timeline_player) == 0 && total_frames < 40000u) {
        rc = opentact_timeline_render(&timeline_player, &synth, pcm_block, 256u);
        if (rc != TACT_OK) {
            fprintf(stderr, "opentact_timeline_render failed: %d\n", (int)rc);
            return 1;
        }
        for (size_t i = 0; i < 256u; ++i) {
            float s = pcm_block[i];
            if (!isfinite(s) || s < -1.0f || s > 1.0f) {
                fprintf(stderr, "invalid PCM sample %f at frame %zu\n", (double)s, total_frames + i);
                return 1;
            }
            float abs_s = fabsf(s);
            if (abs_s > peak) {
                peak = abs_s;
            }
            sum_sq += (double)s * (double)s;
        }
        total_frames += 256u;
    }

    if (opentact_timeline_is_finished(&timeline_player) != 1 || peak <= 0.15f) {
        fprintf(stderr, "timeline synthesis check failed (finished=%d, peak=%f)\n",
                (int)opentact_timeline_is_finished(&timeline_player), (double)peak);
        return 1;
    }
    double rms = sqrt(sum_sq / (double)total_frames);

    /* 7. Apply live TACT_MSG_TOUCH_STATE on TactSynth directly */
    TactTouchState live_touch;
    live_touch.slide_velocity_m_s = touch_pkt.velocity_m_s;
    live_touch.normal_force_n = touch_pkt.normal_force_n;
    live_touch.trigger_impact = touch_pkt.trigger_impact;
    if (opentact_synth_set_touch(&synth, &live_touch) != TACT_OK ||
        opentact_synth_render(&synth, pcm_block, 256u) != TACT_OK) {
        fprintf(stderr, "live touch synthesis failed\n");
        return 1;
    }

    float live_peak = 0.0f;
    for (size_t i = 0; i < 256u; ++i) {
        float s = pcm_block[i];
        if (!isfinite(s) || s < -1.0f || s > 1.0f) {
            fprintf(stderr, "invalid live PCM sample %f\n", (double)s);
            return 1;
        }
        if (fabsf(s) > live_peak) {
            live_peak = fabsf(s);
        }
    }
    if (live_peak <= 0.05f) {
        fprintf(stderr, "expected non-zero live touch peak, got %f\n", (double)live_peak);
        return 1;
    }

    printf("UART CRC-16 check    : OK (bit-flip rejected with TACT_ERR_CRC_MISMATCH)\n");
    printf("Timeline rendered    : %zu frames @ %.0f Hz (peak=%.4f, rms=%.4f)\n",
           total_frames, (double)sample_rate_hz, (double)peak, rms);
    printf("Live touch response  : vel=%.3f m/s, force=%.2f N (peak=%.4f)\n",
           (double)touch_pkt.velocity_m_s, (double)touch_pkt.normal_force_n, (double)live_peak);
    printf("Status               : PASS (zero malloc/free)\n");

    return 0;
}
