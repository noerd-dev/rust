<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../composables/useScreen'
import { __ } from '../runtime/i18n'
import DetailView from '../components/detail/DetailView.vue'
import InfoBox from '../components/ui/InfoBox.vue'

/**
 * noerd::setup-language-detail: the generic detail plus the hint that the
 * default language cannot be deleted.
 */
const screen = useScreen()
const isDefault = computed(() => !!screen.state.modelId && !!screen.state.detailData?.is_default)
</script>

<template>
    <DetailView>
        <template #tab1>
            <InfoBox v-if="isDefault">
                {{ __('This language is set as the default language and cannot be deleted.') }}
            </InfoBox>
        </template>
    </DetailView>
</template>
