<script setup lang="ts">
import { computed } from 'vue'
import { __ } from '../../../runtime/i18n'
import Icon from '../../ui/Icon.vue'

/**
 * The action link next to an email/phone input (noerdEntangled): mailto: or
 * tel: with the number reduced to digits and a leading `+`, shown while the
 * field holds a value.
 */
const props = defineProps<{ kind: 'email' | 'phone'; value: unknown; linkClass: string }>()

const text = computed(() => String(props.value ?? '').trim())
const href = computed(() =>
    props.kind === 'email' ? `mailto:${text.value}` : `tel:${text.value.startsWith('+') ? '+' : ''}${String(props.value ?? '').replace(/\D/g, '')}`,
)
</script>

<template>
    <a v-show="text !== ''" :href="href" :class="linkClass" :title="kind === 'email' ? __('Send email') : __('Call')">
        <Icon :name="kind === 'email' ? 'envelope' : 'phone'" class="h-4 w-4" />
    </a>
</template>
