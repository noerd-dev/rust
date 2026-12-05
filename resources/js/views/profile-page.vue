<script setup lang="ts">
import { useScreen } from '../composables/useScreen'
import NoerdScreen from '../components/NoerdScreen.vue'
import DetailPage from '../components/detail/DetailPage.vue'
import ModalTitle from '../components/detail/ModalTitle.vue'
import ProfileSection from '../components/ui/ProfileSection.vue'

/** Profile area: the person's name, e-mail address and password. */
const screen = useScreen()
</script>

<template>
    <DetailPage>
        <template #header>
            <ModalTitle>
                {{ screen.title.value }}
            </ModalTitle>
        </template>

        <ProfileSection>
            <NoerdScreen :payload="screen.props.value.profileInformation" />
        </ProfileSection>

        <ProfileSection v-if="screen.props.value.password">
            <NoerdScreen :payload="screen.props.value.password" />
        </ProfileSection>
    </DetailPage>
</template>
