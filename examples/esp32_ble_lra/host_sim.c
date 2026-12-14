/**
 * @file host_sim.c
 * @brief Strict C99 host simulator for the ESP32 BLE GATT LRA firmware (zero malloc/free).
 */

#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#include "opentact.h"

#define SIM_SLOTS 4u
#define SIM_SAMPLE_RATE_HZ 8000u
#define SIM_FRAMES 2048u

typedef struct SimEsp32Device {
    TactMaterial slots[SIM_SLOTS];
    uint8_t slot_valid[SIM_SLOTS];
    uint8_t load_slot;
    uint8_t active_slot;
    uint8_t has_seq;
    uint16_t last_seq;
    TactSynth synth;
    uint8_t caps_wire[TACT_BLE_DEVICE_CAPS_SIZE];
} SimEsp32Device;

static int device_init(SimEsp32Device *dev) {
    memset(dev, 0, sizeof(*dev));
    TactBleDeviceCaps caps = {
        0x0007u, SIM_SAMPLE_RATE_HZ, TACT_ACTUATOR_LRA, SIM_SLOTS, 0u, 7u
    };
    size_t written = 0;
    return opentact_ble_encode_device_caps(&caps, dev->caps_wire, sizeof(dev->caps_wire), &written);
}

static int gatt_on_material_load(SimEsp32Device *dev, const uint8_t *att_pkt, size_t len) {
    if (len > OPENTACT_MAX_MATERIAL_BYTES) {
        return TACT_ERR_BUFFER_TOO_SMALL;
    }
    TactMaterial mat;
    int32_t rc = opentact_decode(att_pkt, len, &mat);
    if (rc != TACT_OK) {
        return rc;
    }
    uint8_t slot = dev->load_slot < SIM_SLOTS ? dev->load_slot : 0u;
    dev->slots[slot] = mat;
    dev->slot_valid[slot] = 1u;
    return opentact_synth_init(&dev->synth, &dev->slots[dev->active_slot], SIM_SAMPLE_RATE_HZ, 0u);
}

static int gatt_on_touch_control(
    SimEsp32Device *dev,
    const uint8_t *att_pkt,
    size_t len,
    int *out_accepted
) {
    TactBleTouchPacket pkt;
    int32_t rc = opentact_ble_decode_touch(att_pkt, len, &pkt);
    if (rc != TACT_OK) {
        return rc;
    }
    if (dev->has_seq && !opentact_ble_seq_is_newer(pkt.seq, dev->last_seq)) {
        *out_accepted = 0;
        return TACT_OK;
    }
    dev->has_seq = 1u;
    dev->last_seq = pkt.seq;
    *out_accepted = 1;

    if ((pkt.flags & TACT_BLE_TOUCH_FLAG_SELECT_LOAD_SLOT) != 0u &&
        pkt.material_id < SIM_SLOTS) {
        dev->load_slot = pkt.material_id;
    }

    if (pkt.material_id < SIM_SLOTS && dev->slot_valid[pkt.material_id] &&
        pkt.material_id != dev->active_slot) {
        dev->active_slot = pkt.material_id;
        rc = opentact_synth_init(&dev->synth, &dev->slots[dev->active_slot], SIM_SAMPLE_RATE_HZ, 0u);
        if (rc != TACT_OK) {
            return rc;
        }
    }

    TactTouchState touch;
    if ((pkt.flags & TACT_BLE_TOUCH_FLAG_ACTIVE) != 0u) {
        touch.slide_velocity_m_s = pkt.slide_velocity_m_s;
        touch.normal_force_n = pkt.normal_force_n;
        touch.trigger_impact = (pkt.flags & TACT_BLE_TOUCH_FLAG_TRIGGER_IMPACT) ? 1u : 0u;
    } else {
        touch.slide_velocity_m_s = 0.0f;
        touch.normal_force_n = 0.0f;
        touch.trigger_impact = 0u;
    }
    return opentact_synth_set_touch(&dev->synth, &touch);
}

static float compute_rms(const float *buf, size_t n) {
    double sum_sq = 0.0;
    for (size_t i = 0; i < n; ++i) {
        if (!isfinite(buf[i]) || buf[i] < -1.0f || buf[i] > 1.0f) {
            return -1.0f;
        }
        sum_sq += (double)buf[i] * (double)buf[i];
    }
    return (float)sqrt(sum_sq / (double)n);
}

int main(void) {
    SimEsp32Device dev;
    if (device_init(&dev) != TACT_OK) {
        fprintf(stderr, "device_init failed\n");
        return 1;
    }

    TactBleDeviceCaps caps_read;
    if (opentact_ble_decode_device_caps(dev.caps_wire, sizeof(dev.caps_wire), &caps_read) != TACT_OK ||
        caps_read.actuator_type != TACT_ACTUATOR_LRA ||
        caps_read.sample_rate_hz != SIM_SAMPLE_RATE_HZ) {
        fprintf(stderr, "device capabilities mismatch\n");
        return 1;
    }

    /* Slot 0: Coarse Sandpaper (20 B BLE packet) */
    TactMaterial sandpaper = {0.92f, 0.80f, 0.85f, 0.88f, 0.55f, 0.25f, 218.0f, 1u, 22.0f, 0.15f};
    /* Slot 1: Polished Aluminum (20 B BLE packet) */
    TactMaterial aluminum = {0.04f, 0.08f, 0.18f, 0.98f, 0.12f, 0.72f, 340.0f, 1u, 19.5f, 0.95f};

    uint8_t sp_pkt[OPENTACT_MAX_MATERIAL_BYTES];
    uint8_t al_pkt[OPENTACT_MAX_MATERIAL_BYTES];
    size_t sp_len = 0, al_len = 0;
    if (opentact_encode(&sandpaper, sp_pkt, sizeof(sp_pkt), &sp_len) != TACT_OK ||
        opentact_encode(&aluminum, al_pkt, sizeof(al_pkt), &al_len) != TACT_OK) {
        fprintf(stderr, "material encode failed\n");
        return 1;
    }

    if (gatt_on_material_load(&dev, sp_pkt, sp_len) != TACT_OK) {
        fprintf(stderr, "slot 0 load failed\n");
        return 1;
    }

    /* Select slot 1 via BleTouchPacket SELECT_LOAD_SLOT (Bit 2) before loading aluminum */
    uint8_t ctrl_wire[TACT_BLE_TOUCH_PACKET_SIZE];
    size_t ctrl_len = 0;
    int accepted = 0;
    TactBleTouchPacket sel_slot1 = {
        1u, TACT_BLE_TOUCH_FLAG_SELECT_LOAD_SLOT, 65534u, 0.0f, 0.0f
    };
    if (opentact_ble_encode_touch(&sel_slot1, ctrl_wire, sizeof(ctrl_wire), &ctrl_len) != TACT_OK ||
        gatt_on_touch_control(&dev, ctrl_wire, ctrl_len, &accepted) != TACT_OK ||
        !accepted) {
        fprintf(stderr, "slot selection failed\n");
        return 1;
    }
    if (gatt_on_material_load(&dev, al_pkt, al_len) != TACT_OK) {
        fprintf(stderr, "slot 1 load failed\n");
        return 1;
    }

    /* Verify stale out-of-order seq rejection vs wrap-around (65534 -> 65535 -> 0) */
    TactBleTouchPacket stale_pkt = {0u, TACT_BLE_TOUCH_FLAG_ACTIVE, 65530u, 0.15f, 1.2f};
    opentact_ble_encode_touch(&stale_pkt, ctrl_wire, sizeof(ctrl_wire), &ctrl_len);
    gatt_on_touch_control(&dev, ctrl_wire, ctrl_len, &accepted);
    if (accepted != 0) {
        fprintf(stderr, "stale sequence packet should have been rejected\n");
        return 1;
    }

    /* Active slide + impact on Slot 0 (Sandpaper) with seq=65535 */
    TactBleTouchPacket sp_touch = {
        0u,
        TACT_BLE_TOUCH_FLAG_ACTIVE | TACT_BLE_TOUCH_FLAG_TRIGGER_IMPACT,
        65535u,
        0.18f,
        1.5f
    };
    opentact_ble_encode_touch(&sp_touch, ctrl_wire, sizeof(ctrl_wire), &ctrl_len);
    if (gatt_on_touch_control(&dev, ctrl_wire, ctrl_len, &accepted) != TACT_OK || !accepted) {
        fprintf(stderr, "slot 0 touch control failed\n");
        return 1;
    }

    static float pcm_sp[SIM_FRAMES];
    if (opentact_synth_render(&dev.synth, pcm_sp, SIM_FRAMES) != TACT_OK) {
        fprintf(stderr, "slot 0 synth render failed\n");
        return 1;
    }
    float rms_sp = compute_rms(pcm_sp, SIM_FRAMES);

    /* Switch to Slot 1 (Aluminum) with wrapped seq=0 (RFC 1982 wrap-around) */
    TactBleTouchPacket al_touch = {
        1u,
        TACT_BLE_TOUCH_FLAG_ACTIVE,
        0u,
        0.18f,
        1.5f
    };
    opentact_ble_encode_touch(&al_touch, ctrl_wire, sizeof(ctrl_wire), &ctrl_len);
    if (gatt_on_touch_control(&dev, ctrl_wire, ctrl_len, &accepted) != TACT_OK || !accepted) {
        fprintf(stderr, "slot 1 wrap-around touch control failed\n");
        return 1;
    }

    static float pcm_al[SIM_FRAMES];
    if (opentact_synth_render(&dev.synth, pcm_al, SIM_FRAMES) != TACT_OK) {
        fprintf(stderr, "slot 1 synth render failed\n");
        return 1;
    }
    float rms_al = compute_rms(pcm_al, SIM_FRAMES);

    if (rms_sp < 0.0f || rms_al < 0.0f || !(rms_sp > rms_al * 2.0f)) {
        fprintf(stderr, "unexpected RMS separation: sp=%.4f al=%.4f\n", rms_sp, rms_al);
        return 1;
    }

    printf("OpenTact ESP32 BLE GATT LRA Host Simulator\n");
    printf("Service UUID     : %s\n", OPENTACT_BLE_SERVICE_UUID);
    printf("Device Caps      : %u Hz, LRA, %u slots, fw v%u.%u\n",
           caps_read.sample_rate_hz, caps_read.max_material_slots, caps_read.fw_major, caps_read.fw_minor);
    printf("BLE Load Packets : slot0=%zu B, slot1=%zu B (single BLE 4.0 ATT packets)\n", sp_len, al_len);
    printf("RFC 1982 Seq     : stale seq rejected, wrap 65535 -> 0 accepted\n");
    printf("LRA Output RMS   : sandpaper=%.4f vs aluminum=%.4f\n", rms_sp, rms_al);
    printf("Status           : PASS (zero malloc/free)\n");
    return 0;
}
