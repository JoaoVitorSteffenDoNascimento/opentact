/**
 * @file opentact_ble_lra.ino
 * @brief ESP32 BLE GATT + I2S LRA reference firmware for OpenTact v0.7 (zero malloc/free).
 *
 * Receives single-packet .tact payloads (16-20 B) on Material Load, 8-byte BleTouchPacket
 * streams on Touch Control, and renders 8 kHz tactile PCM frames to an I2S LRA amplifier
 * (e.g., MAX98357A + 170 Hz LRA) using static RAM only.
 */

#include <Arduino.h>
#include <BLEDevice.h>
#include <BLEServer.h>
#include <BLEUtils.h>
#include <driver/i2s.h>

extern "C" {
#include "opentact.h"
}

#define OPENTACT_SLOTS 4u
#define OPENTACT_SAMPLE_RATE_HZ 8000u
#define OPENTACT_DMA_FRAMES 64u

static TactMaterial g_slots[OPENTACT_SLOTS];
static uint8_t g_slot_valid[OPENTACT_SLOTS];
static uint8_t g_load_slot = 0u;
static uint8_t g_active_slot = 0u;
static uint8_t g_has_seq = 0u;
static uint16_t g_last_seq = 0u;

static TactSynth g_synth;
static TactTouchState g_touch = {0.0f, 0.0f, 0u};
static uint8_t g_caps_wire[TACT_BLE_DEVICE_CAPS_SIZE];
static int16_t g_i2s_buf[OPENTACT_DMA_FRAMES * 2u];
static float g_pcm_buf[OPENTACT_DMA_FRAMES];

class MaterialLoadCallback : public BLECharacteristicCallbacks {
    void onWrite(BLECharacteristic *pChar) override {
        String val = pChar->getValue();
        TactMaterial decoded;
        if (opentact_decode((const uint8_t *)val.c_str(), val.length(), &decoded) == TACT_OK) {
            uint8_t slot = g_load_slot < OPENTACT_SLOTS ? g_load_slot : 0u;
            g_slots[slot] = decoded;
            g_slot_valid[slot] = 1u;
            if (slot == g_active_slot) {
                opentact_synth_init(&g_synth, &g_slots[slot], OPENTACT_SAMPLE_RATE_HZ, 0u);
            }
        }
    }
};

class TouchControlCallback : public BLECharacteristicCallbacks {
    void onWrite(BLECharacteristic *pChar) override {
        String val = pChar->getValue();
        TactBleTouchPacket pkt;
        if (opentact_ble_decode_touch((const uint8_t *)val.c_str(), val.length(), &pkt) != TACT_OK) {
            return;
        }
        if (g_has_seq && !opentact_ble_seq_is_newer(pkt.seq, g_last_seq)) {
            return; /* Drop stale or duplicate packet */
        }
        g_has_seq = 1u;
        g_last_seq = pkt.seq;

        if ((pkt.flags & TACT_BLE_TOUCH_FLAG_SELECT_LOAD_SLOT) != 0u &&
            pkt.material_id < OPENTACT_SLOTS) {
            g_load_slot = pkt.material_id;
        }
        if (pkt.material_id < OPENTACT_SLOTS && g_slot_valid[pkt.material_id] &&
            pkt.material_id != g_active_slot) {
            g_active_slot = pkt.material_id;
            opentact_synth_init(&g_synth, &g_slots[g_active_slot], OPENTACT_SAMPLE_RATE_HZ, 0u);
        }

        if ((pkt.flags & TACT_BLE_TOUCH_FLAG_ACTIVE) != 0u) {
            g_touch.slide_velocity_m_s = pkt.slide_velocity_m_s;
            g_touch.normal_force_n = pkt.normal_force_n;
            g_touch.trigger_impact = (pkt.flags & TACT_BLE_TOUCH_FLAG_TRIGGER_IMPACT) ? 1u : 0u;
        } else {
            g_touch.slide_velocity_m_s = 0.0f;
            g_touch.normal_force_n = 0.0f;
            g_touch.trigger_impact = 0u;
        }
        opentact_synth_set_touch(&g_synth, &g_touch);
    }
};

void setup() {
    TactMaterial default_mat = {
        0.35f, 0.30f, 0.30f, 0.70f, 0.35f, 0.65f, 175.0f, 0u, 22.0f, 0.0f
    };
    g_slots[0] = default_mat;
    g_slot_valid[0] = 1u;
    opentact_synth_init(&g_synth, &g_slots[0], OPENTACT_SAMPLE_RATE_HZ, 0u);

    TactBleDeviceCaps caps = {0x0007u, OPENTACT_SAMPLE_RATE_HZ, TACT_ACTUATOR_LRA, OPENTACT_SLOTS, 0u, 7u};
    size_t caps_len = 0;
    opentact_ble_encode_device_caps(&caps, g_caps_wire, sizeof(g_caps_wire), &caps_len);

    i2s_config_t i2s_cfg = {
        .mode = (i2s_mode_t)(I2S_MODE_MASTER | I2S_MODE_TX),
        .sample_rate = OPENTACT_SAMPLE_RATE_HZ,
        .bits_per_sample = I2S_BITS_PER_SAMPLE_16BIT,
        .channel_format = I2S_CHANNEL_FMT_RIGHT_LEFT,
        .communication_format = I2S_COMM_FORMAT_STAND_I2S,
        .intr_alloc_flags = 0,
        .dma_buf_count = 4,
        .dma_buf_len = OPENTACT_DMA_FRAMES,
        .use_apll = false,
        .tx_desc_auto_clear = true,
        .fixed_mclk = 0,
    };
    i2s_driver_install(I2S_NUM_0, &i2s_cfg, 0, NULL);

    BLEDevice::init("OpenTact-LRA");
    BLEServer *server = BLEDevice::createServer();
    BLEService *svc = server->createService(OPENTACT_BLE_SERVICE_UUID);

    BLECharacteristic *mat_char = svc->createCharacteristic(
        OPENTACT_BLE_CHAR_MATERIAL_LOAD_UUID,
        BLECharacteristic::PROPERTY_WRITE | BLECharacteristic::PROPERTY_WRITE_NR
    );
    mat_char->setCallbacks(new MaterialLoadCallback());

    BLECharacteristic *touch_char = svc->createCharacteristic(
        OPENTACT_BLE_CHAR_TOUCH_CONTROL_UUID,
        BLECharacteristic::PROPERTY_WRITE_NR
    );
    touch_char->setCallbacks(new TouchControlCallback());

    BLECharacteristic *caps_char = svc->createCharacteristic(
        OPENTACT_BLE_CHAR_DEVICE_CAPS_UUID,
        BLECharacteristic::PROPERTY_READ
    );
    caps_char->setValue(g_caps_wire, caps_len);

    svc->start();
    BLEDevice::startAdvertising();
}

void loop() {
    if (opentact_synth_render(&g_synth, g_pcm_buf, OPENTACT_DMA_FRAMES) == TACT_OK) {
        size_t written = 0;
        for (size_t i = 0; i < OPENTACT_DMA_FRAMES; ++i) {
            float s = g_pcm_buf[i];
            if (s > 1.0f) s = 1.0f;
            if (s < -1.0f) s = -1.0f;
            int16_t pcm16 = (int16_t)(s * 32767.0f);
            g_i2s_buf[i * 2u] = pcm16;
            g_i2s_buf[i * 2u + 1u] = pcm16;
        }
        i2s_write(I2S_NUM_0, g_i2s_buf, sizeof(g_i2s_buf), &written, portMAX_DELAY);
    }
}
