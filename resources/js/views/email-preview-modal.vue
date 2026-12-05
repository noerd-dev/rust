<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../composables/useScreen'
import { bus } from '../runtime/bus'
import { __ } from '../runtime/i18n'
import DetailPage from '../components/detail/DetailPage.vue'
import ModalTitle from '../components/detail/ModalTitle.vue'
import Button from '../components/ui/Button.vue'

/** noerd::email-preview-modal: a mail template rendered with sample data. */
const screen = useScreen()

/** The placeholders of the subject replaced by the sample values. */
const subject = computed(() => {
    let text = String(screen.state.emailSubject ?? '')
    const sample = screen.state.sampleData && !Array.isArray(screen.state.sampleData) ? (screen.state.sampleData as Record<string, unknown>) : {}
    for (const [placeholder, value] of Object.entries(sample)) {
        text = text.split(placeholder).join(String(value ?? ''))
    }
    return text
})
</script>

<template>
    <DetailPage>
        <template #header>
            <ModalTitle>{{ __('Email Preview') }}</ModalTitle>
        </template>

        <p class="text-sm text-gray-600">{{ __('This is how the email will be displayed with sample data') }}</p>

        <div v-if="screen.state.emailSubject" class="mt-6 rounded border border-gray-200 bg-gray-50 px-6 py-3">
            <div class="mb-1 text-xs font-semibold tracking-wide text-gray-500 uppercase">{{ __('Subject') }}</div>
            <div class="text-base font-medium text-gray-900">{{ subject }}</div>
        </div>

        <div class="mt-6">
            <div class="mb-3 text-xs font-semibold tracking-wide text-gray-500 uppercase">{{ __('Content') }}</div>
            <div class="overflow-hidden rounded border border-gray-200">
                <!-- The preview is untrusted template output: fully sandboxed. -->
                <iframe :srcdoc="screen.state.previewHtml" class="h-[500px] w-full bg-white" sandbox="" :title="__('Email Preview')"></iframe>
            </div>
        </div>

        <template #footer>
            <div class="ml-auto">
                <Button variant="secondary" @click="bus.dispatch('closeTopModal')">{{ __('Close') }}</Button>
            </div>
        </template>
    </DetailPage>
</template>
